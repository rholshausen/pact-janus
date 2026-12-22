# frozen_string_literal: true

require "monitor"
require "pathname"

module PactJanus
  # An answer a provider gave, for a test whose client's response {ShapeRecorder#observe} cannot read itself.
  # +headers+ is a Hash of each header's value, or an Array of its field lines, and +body+ its octets.
  RecordedResponse = Data.define(:status, :headers, :body) do
    def initialize(status:, headers: {}, body: nil) = super
  end

  # Records the shape of what a provider answers, from its own tests (behavioural spec 'shape-recorder'). The
  # tests of a file share one, on any thread, and finish it once, after the last of them. Building one starts
  # nothing.
  class ShapeRecorder
    P = Generated::Protocol
    Op = P::Vocabulary::RequestFrameOp
    private_constant :P, :Op

    # - +shape_dir+: where the shape is written, as <tt><provider>.provider-shape.json</tt>.
    # - +evidence_dir+: where the counts every source recorded are kept, which is not a file to publish.
    # - +source+: whose evidence this is, replaced when it records again: +__FILE__+, for a file's tests.
    # - +policy+: the recorder's judgements, as the protocol spells them (engine-protocol spec §8.5).
    # - +logger+, +engine+: as {Janus#initialize} takes them.
    def initialize(provider:, source: nil, shape_dir: "shapes", evidence_dir: ".janus/evidence", policy: nil,
                   logger: nil, engine: nil)
      @provider = provider
      @source = source&.to_s
      @shape = File.absolute_path("#{provider}.provider-shape.json", shape_dir.to_s)
      @evidence = File.absolute_path("#{provider}.json", evidence_dir.to_s)
      @policy = policy
      @log = Log.new(logger)
      @start = -> { Engine.start(engine, @log) }
      @lock = Monitor.new
    end

    # Records one answer to +operation+, the request's slots that name it:
    # <tt>{ method: "GET", path: path_template("/orders/{id}") }</tt>. +response+ is a Net::HTTPResponse, a
    # {RecordedResponse}, or anything with a +status+, +headers+ and a String +body+, as Rack's, Rails' and
    # Faraday's have. Answers the engine's own answer, with its +warnings+.
    # - +description+: what a report calls the operation, instead of its method and path.
    # - +states+: the names of the provider states it was answered in.
    # - +request+: the request it answers, which the engine checks the operation admits:
    #   <tt>{ method: "GET", path: "/orders/42" }</tt>.
    def observe(operation, response, description: nil, states: nil, request: nil)
      operation = Literal.members(operation) { |slot| Literal.compile(slot) }
      parts = { response: response_slots(response) }
      parts[:request] = Document.plain(request).transform_values { |content| { content: } } if request
      record(description: description || describe(operation), states:, operation: { request: operation },
             parts:)
    end

    # Records one message the provider produced, a {ProducedMessage} as {Verifier#message}'s block returns.
    # +operation+ is what names it: <tt>{ metadata: { queue: "orders.placed" } }</tt>, its +body+, or both.
    # With +request+, the {ProducedMessage} a synchronous one answers, +operation+ is the request's.
    def observe_message(operation, message, description:, states: nil, request: nil)
      operation = Literal.members(operation) { |slot| Literal.compile(slot) }
      parts = { message: message.slots, request: request&.slots }.compact
      record(kind: "message", description:, states:,
             operation: { request ? :request : :message => operation }, parts:)
    end

    # Has the engine write the shape, from every source's evidence, and answers its path, or +nil+ when
    # nothing was observed.
    def finish
      engine, session = @lock.synchronize do
        @finished = true
        [@engine, @session].tap { @engine = @session = nil }
      end
      return unless session

      unless @source
        raise ArgumentError, "finish needs the recorder's source, which says whose evidence this is: " \
                             "ShapeRecorder.new(provider: '#{@provider}', source: __FILE__)"
      end
      write = P::ShapeWrite.new(path: @shape, evidence: @evidence, source: source_name)
      engine.call(Op::PROVIDER_SHAPE_SESSION_FINALISE, P::FinaliseRecording.new(session:, write:)).written
    ensure
      engine&.close
    end

    private

    def record(description:, **observed)
      @lock.synchronize do
        raise Error, "this recorder has finished, so it records nothing more" if @finished

        @engine ||= @start.call
        @session ||= @engine.call(Op::PROVIDER_SHAPE_SESSION_CREATE,
                                  P::StartRecording.new(provider: { name: @provider },
                                                        policy: @policy)).session
        @engine.call(Op::PROVIDER_SHAPE_SESSION_OBSERVE,
                     P::ObserveResponse.new(session: @session, description:, **observed), "'#{description}'")
      end
    end

    # <tt>GET /orders/{id}</tt>: the plain method, and the plain path or its template.
    def describe(operation)
      method = plain(operation["method"])
      path = plain(operation["path"]) || operation.dig("path", "template")
      return "#{method} #{path}" if method && path

      raise ArgumentError, "observe: name the operation with description, since its method and path are " \
                           "not a plain method and a plain path or path_template"
    end

    def plain(node)
      (node["example"] if node && node["shape"] == "equality" && node["example"].is_a?(String))
    end

    # The answer, as the HTTP transport presents one (component-interfaces spec §5.9).
    def response_slots(response)
      headers = response.respond_to?(:headers) ? response.headers : response.to_hash
      lines = headers.to_h.each_with_object({}) do |(name, value), all|
        (all[name.to_s.downcase] ||= []).concat(field_lines(value)) unless value.nil?
      end
      { status: { content: Integer(response.respond_to?(:status) ? response.status : response.code) },
        headers: ({ content: lines } unless lines.empty?),
        body: body_slot(response.body, lines.fetch("content-type", []).first) }.compact
    end

    # A header's field lines: an Array's, or a String's, in which Rack 2 puts a line break between them.
    def field_lines(value)
      Array(value).flat_map { |lines| lines.to_s.empty? ? [""] : lines.to_s.split("\n") }
    end

    def body_slot(body, content_type)
      unless body.nil? || body.is_a?(String)
        raise TypeError, "observe: the response's body is #{body.class}, not a String of its octets; " \
                         "give a PactJanus::RecordedResponse with one"
      end
      return if body.nil? || body.empty?

      { content: [body].pack("m0"), encoded: "base64", "content-type": content_type }.compact
    end

    # A file's source is its path from the working directory, written alike on every system. Any other is as
    # given.
    def source_name
      return @source unless File.file?(@source)

      Pathname(File.absolute_path(@source)).relative_path_from(Dir.pwd).to_s
    rescue ArgumentError
      @source # on another drive
    end
  end
end
