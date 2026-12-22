# frozen_string_literal: true

# A provider's tests, those with <tt>pact_entity: :provider</tt>, which the facade does not run yet.
module PactProducerDsl
  module ClassMethods
    %i[http_pact_provider grpc_pact_provider message_pact_provider mixed_pact_provider].each do |name|
      define_method(name) do |*, **|
        raise Pact::NotPortedError, "#{name} is not in pact_janus_facade yet (staged plan S6.1b6d): keep " \
                                    "this suite on the pact gem until it is, or use PactJanus::Verifier"
      end
    end
  end
end

RSpec.configure { |config| config.extend PactProducerDsl::ClassMethods, pact_entity: :provider }
