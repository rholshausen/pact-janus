# frozen_string_literal: true

require "json"

module PactJanus
  # What every generated type is (ADR 0139): a view over a protocol document, which it keeps exactly as
  # +JSON.parse+ returned it. A generated class says which members it has and how each is read; the rest
  # is here.
  #
  # A document read and written back is unchanged, whatever is in it: a member its class does not name, as a
  # newer engine may send (engine-protocol spec §2.2), and the difference between an absent member and a
  # null one. A reader answers +nil+ to both; {#key?} tells them apart, and {#[]} reads what no reader names.
  class Document
    # Each reader's name, and the member it reads.
    MEMBERS = {}.freeze
    # The readers whose members the schema requires.
    REQUIRED = [].freeze

    class << self
      # A view of +document+, a Hash with String keys. Nothing is checked: what it says is its writer's.
      def read(document)
        raise TypeError, "#{name} is read from a Hash, not #{document.class}" unless document.is_a?(Hash)

        allocate.tap { |view| view.instance_variable_set(:@document, document) }
      end

      def parse(json) = read(JSON.parse(json))

      # +value+ read as +type+: a generated class, +[type]+, <tt>{ String => type }</tt>, or +nil+ for a
      # value left as it is. A value of another form than the schema's is left as it is too.
      def view(value, type)
        case [type, value]
        in [Class, Hash] then type.read(value)
        in [[of], Array] then value.map { |each| view(each, of) }
        in [Hash, Hash] then value.transform_values { |each| view(each, type.values.first) }
        else value
        end
      end

      # +value+ as JSON has it: documents as Hashes, and a Hash's keys as Strings.
      def plain(value)
        case value
        when Document then value.to_h
        when Hash then value.to_h { |key, each| [key.to_s, plain(each)] }
        when Array then value.map { |each| plain(each) }
        else value
        end
      end
    end

    # A new document of these members, each under its reader's name. A member given +nil+ is left out. One
    # the type does not have is refused, and so is leaving out one it requires.
    def initialize(**members)
      given = members.compact
      unknown = members.keys - self.class::MEMBERS.keys
      raise ArgumentError, "#{self.class} has no member #{unknown.join(", ")}" if unknown.any?

      missing = self.class::REQUIRED - given.keys
      raise ArgumentError, "#{self.class} needs #{missing.join(", ")}" if missing.any?

      @document = given.to_h { |name, value| [self.class::MEMBERS.fetch(name), Document.plain(value)] }
    end

    # The document itself, not a copy.
    def to_h = @document

    def to_json(*) = @document.to_json(*)

    # A member by the name it has in the document, as it was parsed.
    def [](member) = @document[member]

    def key?(member) = @document.key?(member)

    def ==(other) = other.class == self.class && other.to_h == @document
    alias eql? ==

    def hash = [self.class, @document].hash

    # The members it has, and none of their values, which may be a credential's.
    def inspect = "#<#{self.class} #{@document.keys.join(", ")}>"

    private

    def member(name, type = nil) = Document.view(@document[name], type)
  end
end
