# frozen_string_literal: true

require "fileutils"
require "json"
require "open3"
require "tmpdir"

# The pact gem's own provider tests (spec/pact/consumers), of its Rails test app. They run as its users run
# theirs: in a process of their own, by its Rake task, from the application's directory.
RSpec.describe "the pact gem's provider tests", :contracts do
  spec = __dir__
  facade = File.join(Plugins::FACADE, "spec")
  message_pact = "pact-ruby-test-app-async-message-consumer-pact-ruby-test-app-async-message-provider"

  around do |example|
    recorded = File.expand_path("pacts")
    Dir.mktmpdir("janus-provider-tests-") do |dir|
      FileUtils.mkdir_p(File.join(dir, "spec/pact"))
      FileUtils.cp_r([File.join(facade, "internal"), File.join(spec, "internal"),
                      File.join(spec, "rails_helper.rb")], File.join(dir, "spec"))
      FileUtils.cp_r([File.join(facade, "pact/consumers"), File.join(spec, "pact/consumers")],
                     File.join(dir, "spec/pact"))
      File.write(File.join(dir, "Rakefile"), "load \"pact/tasks/pact.rake\"\n")
      Dir.chdir(dir) { example.metadata[:recorded] = recorded and example.run }
    end
  end

  # Each interaction +rake pact:verify+ says it verified. A contract's says which variant.
  def verify
    output, status = Open3.capture2e("bundle", "exec", "rake", "pact:verify")
    expect(status).to be_success, output
    expect(output).to include("5 examples, 0 failures, 1 pending"), output
    output.scan(/^  ok +(.*?)(?: \[base\])?$/).flatten.sort
  end

  it "verifies the pacts the pact gem wrote" do
    FileUtils.cp_r(File.join(spec, "pacts"), "spec")
    FileUtils.cp(File.join(facade, "pacts", "#{message_pact}.json"), "spec/pacts")
    expect(verify).to eq(["", "a customer created message", "an HTTP request to /matt", "getting a pet",
                          "pet message as json", "pet message as proto", "updating a pet"])
  end

  it "verifies the contracts the facade recorded" do |example|
    FileUtils.cp_r(example.metadata[:recorded], "spec/pacts")
    expect(verify).to eq(["a call to Pets/PetById", "a customer created message", "an HTTP request to /matt",
                          "getting a pet", "pet message as json", "pet message as proto", "updating a pet"])
  end
end
