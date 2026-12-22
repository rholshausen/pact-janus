# frozen_string_literal: true

# translation/regex-flags-refused, in Ruby: a Regexp's flags are not in its source, which is all a shape's
# pattern is.
require 'pact_janus'

RSpec.describe 'a Regexp as a pattern' do
  include PactJanus::Shapes

  it('pattern with flags') { regex(/ord-\d+/i, 'ORD-42') }

  it('pattern without flags') { regex(/ord-\d+/, 'ord-42') }
end
