# frozen_string_literal: true

require "json"
require "pathname"

# The specification's documents: read from JANUS_SPEC when it names a directory (an unpacked
# janus-spec.tar.gz, whose paths are the repository's), and from this repository otherwise.
module SpecDocuments
  ROOT = Pathname(ENV["JANUS_SPEC"] || File.expand_path("../../../..", __dir__))

  module_function

  # Every ```json block in the engine protocol's worked examples, with where it is.
  def example_frames
    files("Documentation/specs/engine-protocol/examples/**/*.md").flat_map do |path|
      blocks = path.read(encoding: "UTF-8").scan(/^\s*```json\n(.*?)^\s*```$/m)
      blocks.each_with_index.map { |(block), index| ["#{path.basename} block #{index}", JSON.parse(block)] }
    end
  end

  def corpus_contracts
    files("corpora/contracts/**/*.janus.json").map do |path|
      [path.basename.to_s, JSON.parse(path.read(encoding: "UTF-8"))]
    end
  end

  def files(pattern) = ROOT.glob(pattern).sort
end
