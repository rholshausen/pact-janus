# frozen_string_literal: true

# The generated bindings read what the engine and the specifications write, every member of it (staged plan
# S6.1b1, ADR 0139): every frame in the engine protocol's worked examples through its envelope type, the
# engine/hello bodies among them through Hello and HelloResult, and every contract in the corpus through
# Contract.
RSpec.describe PactJanus::Generated do
  # A document holds what it was read from, so comparing it with that would prove nothing. It is built again
  # from what its readers answer instead, and from the members no reader names.
  def rebuild(value)
    case value
    when PactJanus::Document
      type = value.class
      present = type::MEMBERS.select { |_, member| value.key?(member) && !value[member].nil? }
      built = type.new(**present.to_h { |reader, _| [reader, rebuild(value.public_send(reader))] })
      unread = value.to_h.except(*present.values)
      type.read(built.to_h.merge(unread))
    when Array then value.map { |each| rebuild(each) }
    when Hash then value.transform_values { |each| rebuild(each) }
    else value
    end
  end

  def expect_every_member_read(type, document, what)
    expect(rebuild(type.read(document)).to_h).to eq(document), "#{what} is not what #{type} reads"
  end

  def generated_types(within = described_class)
    within.constants.map { |name| within.const_get(name) }.flat_map do |constant|
      next [] unless constant.is_a?(Module)

      (constant < PactJanus::Document ? [constant] : []) + generated_types(constant)
    end
  end

  let(:protocol) { described_class::Protocol }

  it "reads every example frame through its envelope" do
    frames = SpecDocuments.example_frames
    expect(frames.size).to be > 50
    envelopes = {
      "request" => protocol::RequestFrame,
      "response" => protocol::ResponseFrame,
      "event" => protocol::EventFrame
    }
    frames.each { |what, frame| expect_every_member_read(envelopes.fetch(frame["type"]), frame, what) }
  end

  it "reads the example engine/hello bodies" do
    frames = SpecDocuments.example_frames
    hellos = frames.select { |_, frame| frame["op"] == "engine/hello" }
    results = frames.select { |_, frame| frame.dig("ok", "engine").is_a?(Hash) }
    expect([hellos, results]).to all(be_any)
    hellos.each { |what, frame| expect_every_member_read(protocol::Hello, frame["body"], what) }
    results.each { |what, frame| expect_every_member_read(protocol::HelloResult, frame["ok"], what) }
  end

  it "reads every contract in the corpus" do
    contracts = SpecDocuments.corpus_contracts
    expect(contracts).not_to be_empty
    contracts.each { |what, contract| expect_every_member_read(described_class::Contract::Contract, contract, what) }
  end

  it "reads a nested document as its type" do
    _, contract = SpecDocuments.corpus_contracts.first
    interaction = described_class::Contract::Contract.read(contract).interactions.first
    expect(interaction).to be_a(described_class::Contract::Interaction)
    expect(interaction.description).to eq(contract["interactions"].first["description"])
  end

  it "has a reader of its own for every member of every type" do
    types = generated_types
    expect(types.size).to be > 150
    types.each { |type| expect(type.instance_methods(false)).to match_array(type::MEMBERS.keys), type.name }
  end

  # Each reader names its type in its body, so a name that does not resolve is found only by calling it.
  it "names only types that exist" do
    generated_types.each do |type|
      view = type.read({})
      type::MEMBERS.each_key { |reader| expect(view.public_send(reader)).to be_nil }
    end
  end

  it "has each open vocabulary's known values as constants" do
    operations = protocol::Vocabulary::RequestFrameOp
    expect(operations::ENGINE_HELLO).to eq("engine/hello")
    expect(operations::KNOWN).to include("consumer-session/create")
  end
end
