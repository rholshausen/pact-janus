# frozen_string_literal: true

require "digest"
require "fileutils"
require "open-uri"
require "rbconfig"

module PactJanus
  # The janus-engine this SDK was released with (ADR 0029, ADR 0060): fetched on first use, kept in a cache
  # the other SDKs share, and never run unless its SHA-256 is the pinned one.
  # @api private
  module Release
    Pin = Data.define(:repository, :version, :sha256)

    BUILD = "in a pact-janus checkout, build it with `cargo build -p pact_janus_cli --bin janus-engine` " \
            "and set JANUS_ENGINE to target/debug/janus-engine"
    private_constant :BUILD

    module_function

    # The engine's path, fetching it first when the cache does not have it. +mirror+ holds each release's
    # files, as <tt><mirror>/v<version>/<file></tt>.
    def resolve(pin: PIN, cache: self.cache, mirror: self.mirror(pin))
      asset = self.asset
      expected = pin.sha256[asset]
      raise EngineNotStartedError, unavailable("No janus-engine is released for #{platform}") unless expected

      path = File.join(cache, pin.version, asset)
      return path if digest(path) == expected

      url = "#{mirror}/v#{pin.version}/#{asset}"
      # Once per machine and version, and long enough to look like a hang if it said nothing.
      $stderr.puts("pact-janus: fetching janus-engine #{pin.version} from #{url}")
      keep(fetch(url, pin, expected), path, expected)
    end

    # What a release calls the engine for this machine, or +nil+ when none is released for it.
    def asset(host_os = RbConfig::CONFIG["host_os"], host_cpu = RbConfig::CONFIG["host_cpu"])
      cpu = { "x86_64" => "x86_64", "x64" => "x86_64", "amd64" => "x86_64", "arm64" => "aarch64",
              "aarch64" => "aarch64" }[host_cpu]
      return unless cpu

      case host_os
      when /linux/ then "janus-engine-#{cpu}-unknown-linux-musl"
      when /darwin/ then "janus-engine-#{cpu}-apple-darwin"
      when /mingw|mswin/ then "janus-engine-x86_64-pc-windows-msvc.exe" if cpu == "x86_64"
      end
    end

    def cache(env = ENV, host_os = RbConfig::CONFIG["host_os"])
      return env["JANUS_ENGINE_CACHE"] unless env.fetch("JANUS_ENGINE_CACHE", "").empty?

      user = case host_os
             when /mingw|mswin/ then env["LOCALAPPDATA"] || File.join(Dir.home, "AppData", "Local")
             when /darwin/ then File.join(Dir.home, "Library", "Caches")
             else env["XDG_CACHE_HOME"] || File.join(Dir.home, ".cache")
             end
      File.join(user, "pact-janus", "engines")
    end

    def mirror(pin = PIN, env = ENV)
      named = env.fetch("JANUS_ENGINE_MIRROR", "").sub(%r{/+\z}, "")
      named.empty? ? "https://github.com/#{pin.repository}/releases/download" : named
    end

    # Why +command+ did not start, and how to get one that does. +source+ is what named it.
    def not_started(command, source, error)
      reason = case error
               when Errno::ENOENT then "#{"#{source} names " if source}#{command}, which does not exist"
               when Errno::EACCES then "#{command} is not executable (chmod +x it)"
               else "#{command} could not be run: #{error.message}"
               end
      fixes = source ? ["leave out #{source}, and the SDK fetches the janus-engine it was released with"] : []
      unavailable(reason, *fixes)
    end

    def unavailable(reason, *fixes)
      if asset
        release = "https://github.com/#{PIN.repository}/releases/tag/v#{PIN.version}"
        fixes += ["download #{asset} from #{release}, " \
                  "make it executable, and set JANUS_ENGINE to its path"]
      end
      ["#{reason}.", "", "The SDK runs the Janus engine as a program of its own. To get one, either:",
       *[*fixes, BUILD].map { |fix| "  - #{fix}" }].join("\n")
    end

    def platform = "#{RbConfig::CONFIG["host_os"]}/#{RbConfig::CONFIG["host_cpu"]}"

    def digest(path) = File.file?(path) ? Digest::SHA256.file(path).hexdigest : nil

    def fetch(url, pin, expected)
      bytes = URI.parse(url).open("rb", &:read)
      actual = Digest::SHA256.hexdigest(bytes)
      return bytes if actual == expected

      raise EngineNotStartedError, unavailable("#{url} is not the janus-engine that was pinned: its " \
                                               "SHA-256 is #{actual}, and the pin says #{expected}")
    rescue EngineNotStartedError
      raise
    rescue StandardError => e
      mirror = "set JANUS_ENGINE_MIRROR to a server holding its release files, as <mirror>/v<version>/<file>"
      raise EngineNotStartedError,
            unavailable("janus-engine #{pin.version} could not be fetched from #{url}: #{e.message}", mirror)
    end

    # Written beside its name and moved there, so that a run cut short never leaves half an engine, and of
    # two at once either's is whole.
    def keep(bytes, path, expected)
      FileUtils.mkdir_p(File.dirname(path))
      partial = "#{path}.#{Process.pid}.partial"
      File.binwrite(partial, bytes)
      File.chmod(0o755, partial)
      File.rename(partial, path)
      path
    rescue SystemCallError
      FileUtils.rm_f(partial)
      # Windows does not replace a program that is running, which another process's copy may be.
      raise unless digest(path) == expected

      path
    end
  end
  private_constant :Release
end
