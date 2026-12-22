# frozen_string_literal: true

RSpec.describe PactJanus::Document do
  let(:shape) { PactJanus::Generated::Shape::Shape }
  let(:error) { PactJanus::Generated::Protocol::EngineError }

  it "keeps a member its type does not name" do
    read = shape.parse('{"shape":"type","example":1,"from-a-newer-engine":[1.0]}')
    expect(read["from-a-newer-engine"]).to eq([1.0])
    expect(JSON.generate(read)).to eq('{"shape":"type","example":1,"from-a-newer-engine":[1.0]}')
  end

  it "tells a null member from an absent one" do
    read = shape.read({ "shape" => "equality", "example" => nil })
    expect([read.example, read.key?("example")]).to eq([nil, true])
    expect([read.max, read.key?("max")]).to eq([nil, false])
  end

  it "is built of other documents, and of Hashes with Symbol keys" do
    built = shape.new(shape: "object", members: { id: shape.new(shape: "integer", example: 1) })
    id = { "shape" => "integer", "example" => 1 }
    expect(built.to_h).to eq("shape" => "object", "members" => { "id" => id })
    expect(built.members["id"]).to eq(shape.new(shape: "integer", example: 1))
  end

  it "leaves out a member given nil, and keeps one given false" do
    built = shape.new(shape: "type", max: nil, example: false)
    expect(built.to_h).to eq("shape" => "type", "example" => false)
  end

  it "refuses a member its type does not have" do
    expect { shape.new(shape: "type", exmaple: 1) }.to raise_error(ArgumentError, /has no member exmaple/)
    expect { shape.read({ "shape" => "type" }).exmaple }.to raise_error(NoMethodError)
  end

  it "refuses to be built without a member its type requires" do
    expect { shape.new(example: 1) }.to raise_error(ArgumentError, /needs shape/)
  end

  it "reads a value of another form than its schema's as it is" do
    expect(shape.read({ "shape" => "type", "items" => "later" }).items).to eq("later")
    expect { shape.read([]) }.to raise_error(TypeError, /not Array/)
  end

  it "shows no value when inspected, since one may be a credential" do
    auth = PactJanus::Generated::Protocol::BrokerAuth.read({ "kind" => "bearer", "token" => "s3cret" })
    expect(auth.inspect).to eq("#<PactJanus::Generated::Protocol::BrokerAuth kind, token>")
  end
end
