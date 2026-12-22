# frozen_string_literal: true

module Pact
  module Consumer
    # The protobuf plugin, as the builders that name no plugin use it.
    module Protobuf
      PLUGIN_NAME = "protobuf"
      PLUGIN_VERSION = "0.6.5"

      # The members that tell the plugin which +.proto+ file describes the contents. Yields what is wrong
      # with one that does not exist.
      def self.file(path, include_dirs)
        found = File.expand_path(path)
        yield "proto file #{path} does not exist" unless File.exist?(found)
        includes = include_dirs.map { |dir| File.expand_path(dir) }
        return { "pact:proto": found } if includes.empty?

        { "pact:proto": found, "pact:protobuf-config": { additionalIncludes: includes } }
      end
    end
  end
end
