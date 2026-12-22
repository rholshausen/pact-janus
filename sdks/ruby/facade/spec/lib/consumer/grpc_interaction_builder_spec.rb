# frozen_string_literal: true

RSpec.describe Pact::Consumer::GrpcInteractionBuilder do
  subject { described_class.new(nil) }

  let(:proto_path) { Rails.root.join('deps/services/pet_store/grpc/pet_store.proto').to_s }
  let(:builder) do
    subject
      .with_service(proto_path, 'Pets/PetById')
      .with_request(param: 'some data')
      .will_respond_with(result: 'some data')
  end

  it 'builds proper json' do
    result = JSON.parse(builder.interaction_json)
    expect(result).to eq(
      'pact:content-type' => 'application/protobuf',
      'pact:proto' => File.expand_path(proto_path).to_s,
      'pact:proto-service' => 'Pets/PetById',
      'request' => {
        'param' => 'some data'
      },
      'response' => {
        'result' => 'some data'
      }
    )
  end

  describe '#reference' do
    it 'queues the reference and returns self' do
      result = subject.reference('group', 'name', 'value')
      expect(subject.instance_variable_get(:@references)).to eq([%w[group name value]])
      expect(result).to be(subject)
    end

    it 'raises when group is blank' do
      expect do
        subject.reference('', 'name', 'value')
      end.to raise_error(described_class::InteractionBuilderError, /group is required/)
    end

    it 'raises when name is blank' do
      expect do
        subject.reference('group', '', 'value')
      end.to raise_error(described_class::InteractionBuilderError, /name is required/)
    end

    it 'raises when value is blank' do
      expect do
        subject.reference('group', 'name', '')
      end.to raise_error(described_class::InteractionBuilderError, /value is required/)
    end
  end
end
