# frozen_string_literal: true

require "rspec/core"
require_relative "../pact_janus"

module PactJanus
  # What <tt>require "pact_janus/rspec"</tt> gives an example group (STYLE.md, "Test-framework integration").
  module ExampleGroups
    # The group's one {Janus}, with {Janus#initialize}'s arguments: a method of its examples, and of the group
    # and those nested in it, called +janus+. It is finalised after the last of them, whether or not they
    # passed, and a contract the engine withholds is an error of the group's.
    def use_janus(**)
      Janus.new(**).tap do |janus|
        define_method(:janus) { janus }
        define_singleton_method(:janus) { janus }
        after(:context) { janus.finalise }
      end
    end

    # {Janus#execute} as an example for each variant the engine selects, named by its variant. The block is an
    # example's, and is given what +execute+ gives one. It starts the engine as the file loads, since only the
    # engine knows the variants.
    def each_variant(interaction, &test)
      written = caller
      janus.variants(interaction).each do |variant|
        it(variant.name, caller: written) { variant.run { |*given| instance_exec(*given, &test) } }
      end
    end

    # A {ShapeRecorder} for the group, with {ShapeRecorder#initialize}'s arguments, called +shape_recorder+ in
    # its examples. The group's file is its source, and it is finished after the last of them.
    def use_shape_recorder(**)
      ShapeRecorder.new(source: metadata[:absolute_file_path], **).tap do |recorder|
        define_method(:shape_recorder) { recorder }
        after(:context) { recorder.finish }
      end
    end
  end
end

RSpec.configure { |config| config.extend PactJanus::ExampleGroups }
