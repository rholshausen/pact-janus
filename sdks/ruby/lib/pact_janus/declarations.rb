# frozen_string_literal: true

module PactJanus
  # The documents a test names files in, as the engine takes them: each path from the root, since the engine
  # resolves none.
  # @api private
  module Declarations
    # What has a root is said of the text, as every SDK says it, and not left to File (behavioural spec
    # 'janus').
    ROOTED = Gem.win_platform? ? %r{\A(?:[/\\]|[A-Za-z]:[/\\])} : %r{\A/}

    module_function

    # Each declared component, a file's resolved against the working directory.
    def components(declarations)
      (declarations || []).map do |declaration|
        declaration = Document.plain(declaration)
        source = declaration["source"] || {}
        next declaration unless source["kind"] == "file" && source["reference"]

        declaration.merge("source" => source.merge("reference" => rooted(source["reference"])))
      end
    end

    # The declaration of the plugin bridge at +program+, as +janus verify+ writes it (ADR 0110, ADR 0112).
    def plugin_bridge(program)
      {
        source: { kind: "subprocess", reference: rooted(program) },
        grants: { env: %w[PACT_PLUGIN_DIR HOME USERPROFILE PACT_DO_NOT_TRACK RUST_LOG] },
        limits: { "deadline-ms": 30_000 }
      }
    end

    def rooted(path) = path.to_s.match?(ROOTED) ? path.to_s : File.absolute_path(path.to_s)
  end
  private_constant :Declarations
end
