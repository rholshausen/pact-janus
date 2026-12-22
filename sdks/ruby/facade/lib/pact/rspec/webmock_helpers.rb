# frozen_string_literal: true

# Lets a provider's test, and the provider it serves, use the network a suite has turned off.
module WebmockHelpers
  def self.turned_off
    return yield if !defined?(::WebMock) || ::WebMock::Config.instance.allow_net_connect

    config = ::WebMock::Config.instance
    was = { allow_localhost: config.allow_localhost, allow: config.allow,
            net_http_connect_on_start: config.net_http_connect_on_start }
    ::WebMock.allow_net_connect!
    begin
      yield
    ensure
      ::WebMock.disable_net_connect!(was)
    end
  end
end
