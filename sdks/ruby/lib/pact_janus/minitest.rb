# frozen_string_literal: true

require "minitest"
require_relative "../pact_janus"

module PactJanus
  # What <tt>require "pact_janus/minitest"</tt> gives a Minitest::Test class (STYLE.md, "Test-framework
  # integration").
  module TestClasses
    # The class's one {Janus}, with {Janus#initialize}'s arguments: a method of its tests, and of the class,
    # called +janus+. It is finalised after the run's last test, since Minitest says when a run has ended and
    # not when a class has. A contract the engine withholds fails the run.
    def use_janus(**)
      Janus.new(**).tap do |janus|
        define_method(:janus) { janus }
        define_singleton_method(:janus) { janus }
        AfterRun.add(self) { janus.finalise }
      end
    end

    # {Janus#execute} as a test for each variant the engine selects, named by its variant, and numbered as
    # Minitest::Spec's are. The block is a test's, and is given what +execute+ gives one. It starts the engine
    # as the file loads, since only the engine knows the variants.
    def each_variant(interaction, &test)
      janus.variants(interaction).each do |variant|
        run = proc { variant.run { |*given| instance_exec(*given, &test) } }
        next it(variant.name, &run) if respond_to?(:it)

        number = public_instance_methods.grep(/\Atest_\d{4}_/).size + 1
        define_method(format("test_%<number>04d_%<name>s", number:, name: variant.name), &run)
      end
    end

    # A {ShapeRecorder} for the class, with {ShapeRecorder#initialize}'s arguments, called +shape_recorder+ in
    # its tests. The file that calls this is its source, and it is finished after the run's last test.
    def use_shape_recorder(**)
      ShapeRecorder.new(source: caller_locations(1, 1).first.absolute_path, **).tap do |recorder|
        define_method(:shape_recorder) { recorder }
        AfterRun.add(self) { recorder.finish }
      end
    end
  end

  # What is ended after a Minitest run, by the process that ran the tests. Rails' parallel tests run in forks,
  # where Minitest runs nothing at the end, and what one exits with is not looked at: a pipe opened before
  # them tells the process that forked them.
  # @api private
  module AfterRun
    @endings = []
    @process = Process.pid

    class << self
      def add(suite, &ending)
        first if @endings.empty?
        @endings << [suite, ending]
        suite.include(Enlisted)
      end

      # Has a forked process end the suites it runs a test of.
      def enlist
        return if @process == Process.pid

        @process = Process.pid
        at_exit { finish }
      end

      private

      def first
        @told, @tell = IO.pipe
        ::Minitest.after_run do
          finish
          # A byte of its own, so that the read never waits: Windows does not say whether a pipe is empty.
          @tell.write(" ")
          # Nothing Minitest runs by now can fail the run.
          at_exit { exit(1) } if @told.readpartial(4096).include?(".")
        end
      end

      # Ends every suite, whatever the others came to, and tells of one that did not end well.
      def finish
        @endings.each do |suite, ending|
          ending.call
        rescue StandardError => e
          $stderr.puts("\n#{suite}: #{e.message}")
          @tell.write(".")
        end
      end
    end

    # Notes the process a test runs in.
    module Enlisted
      def before_setup
        AfterRun.enlist
        super
      end
    end
  end
  private_constant :AfterRun
end

Minitest::Test.extend(PactJanus::TestClasses)
