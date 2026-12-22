# Shapes: describing what you need

A shape says which values your code accepts in one place of an interaction. The mock serves your code
the shape's example, and the provider is held to the shape.

The helpers are the same in every SDK, spelled the language's way:

| TypeScript | Java (`io.pact.janus.sdk.Shapes`) | Rust (`pact_janus::shapes`) | Ruby (`PactJanus::Shapes`) |
|---|---|---|---|
| `import { integer, … } from "pact-janus"` | `import static io.pact.janus.sdk.Shapes.*;` | `use pact_janus::{shapes::*, template};` | `include PactJanus::Shapes` |
| `eachLike`, `anyOf`, `oneOf` | `eachLike`, `anyOf`, `oneOf` | `each_like`, `any_of`, `one_of` | `each_like`, `any_of`, `one_of` |
| `boolean(true)` | `bool(true)` (`boolean` is a keyword) | `boolean(true)` | `boolean(true)` |
| `{ a: 1 }` | `map("a", 1)` | `template!({ "a": 1 })` | `{ a: 1 }` |

## Plain values

A plain value, written where a shape could go, means **exactly that value**:

| You write | It accepts |
|---|---|
| `200`, `"GET"`, `true`, `null` | that value and no other |
| an object `{ id: integer(1), kind: "order" }` | an object with those members, each matching its own shape. **Members you do not name are allowed and ignored** |
| a list `["a", "b"]` | a list of exactly that length, each element matching in its position |

Ignoring unnamed members is deliberate: a provider adding a field must never break a consumer. To
insist a member is absent, use [`forbidden`](#forbidden).

## Values

| Shape | Accepts | Notes |
|---|---|---|
| `integer(42)` | any whole number | Read from how the number is written: `100.0` is a decimal, not an integer |
| `decimal(9.99)` | any number written with a fractional part | |
| `number(1.5)` | any number | |
| `string("SKU-1")` | any string | |
| `boolean(true)` | `true` or `false` | `bool(true)` in Java |
| `datetime("2026-07-30T10:00:00Z")` | a string that parses as an ISO 8601 date-time | |
| `datetime("30/07/2026 10:00", "dd/MM/yyyy HH:mm")` | a string that parses under the format | Formats use Java's `DateTimeFormatter` patterns, as Pact's do. Rust: `datetime_formatted`. Ruby: `datetime(…, format: …)` |
| `date("2026-07-30")`, `time("10:00:00")` | an ISO 8601 date, or time of day | Both take a format too. Rust: `date_formatted`, `time_formatted`. Ruby: `format:` |
| `regex(/^[A-Z]{3}-\d+$/, "ABC-1")` | a string the pattern matches | See below |
| `anyOf("PENDING", "SHIPPED")` | one of the listed values | Strings, numbers, booleans or `null`. The first is the example. Each value is a variant |

The example must itself be accepted: `integer("42")` or `regex(/^\d+$/, "abc")` is refused when the
interaction is added, with a message pointing at it.

### Regular expressions

- **A pattern matches anywhere in the string unless you anchor it.** `regex(/\d{4}/, "1234")` accepts
  `"card 1234 ok"`. Write `^` and `$` to match the whole value. (Patterns in v1–v4 pact files, which match
  the whole value, are anchored for you when they are read.)
- The syntax is that of Rust's [`regex` crate](https://docs.rs/regex/latest/regex/#syntax), close to
  RE2's: no backreferences and no look-around. The same pattern means the same thing in every SDK.
- In TypeScript, a `RegExp` or a string; in Java, a `String` or `Pattern`; in Rust, a `&str`; in
  Ruby, a `Regexp` or a `String`. Put flags inside the pattern, `(?i)`, rather than on a `RegExp`, `Pattern` or
  `Regexp`.

## Structure

### optional

`optional(shape)`: the member **may be absent**. When present, it must match `shape`. It is not the same
as `null`: a member that is present with the value `null` does not match `optional(string("x"))`.

Your code is tested both ways: once with the member and once without (see [Variants](variants.md)).

```ts
shippedAt: optional(datetime("2026-07-30T10:00:00Z")),
```

`optional` only makes sense for an object member (or a part that may be missing, such as a body). It
cannot wrap a list element or the whole response.

### nullable

`nullable(shape)`: the value **may be `null`**. `optional(nullable(string("x")))` may be absent, `null`,
or a string, and is tested all three ways.

### forbidden

`forbidden()`: the member **must not be present**. Use it to make sure something is never sent, such as
a field that must not leak:

```ts
body: { id: integer(1), passwordHash: forbidden() }
```

### eachLike

`eachLike(element)`: a list whose every element matches `element`. By default it has **at least one
element**, and the test runs with one element and with two.

| TypeScript | Java | Rust | Ruby | Accepts |
|---|---|---|---|---|
| `eachLike(e)` | `eachLike(e)` | `each_like(e)` | `each_like(e)` | 1 or more |
| `eachLike(e, { min: 0 })` | `eachLike(e, Cardinality.min(0))` | `each_like_bounded(e, Bounds::default().min(0))` | `each_like(e, min: 0)` | 0 or more: also tested empty |
| `eachLike(e, { min: 2, max: 5 })` | `eachLike(e, Cardinality.between(2, 5))` | `each_like_bounded(e, Bounds::default().min(2).max(5))` | `each_like(e, min: 2, max: 5)` | 2 to 5: tested with 2, 3 and 5 |

Every element is like the one you described, so an `optional` member inside the element is either present
in every element or absent from every element, within one variant.

Say `{ min: 0 }` when the list really may be empty. Your code is then tested with an empty list.

### oneOf

`oneOf(discriminator, alternatives)`: an object that is one of several kinds, told apart by one member.
Each alternative is an object whose discriminator member is a fixed value:

```ts
payment: oneOf("type", {
  card: { type: "card", last4: regex(/^\d{4}$/, "1234") },
  invoice: { type: "invoice", dueDate: date("2026-08-30") },
}),
```

```java
"payment", oneOf("type", map(
    "card", map("type", "card", "last4", regex("^\\d{4}$", "1234")),
    "invoice", map("type", "invoice", "dueDate", date("2026-08-30"))))
```

```rust
"payment": one_of("type", [
  ("card", template!({ "type": "card", "last4": regex(r"^\d{4}$", "1234") })),
  ("invoice", template!({ "type": "invoice", "dueDate": date("2026-08-30") })),
]),
```

```ruby
payment: one_of("type", {
  card: { type: "card", last4: regex(/^\d{4}$/, "1234") },
  invoice: { type: "invoice", dueDate: date("2026-08-30") }
}),
```

Each alternative is a variant. A value whose `type` is something else fails with a message saying so,
not with "nothing matched".

There is no union of arbitrary shapes: `anyOf` is a set of values, and `oneOf` a set of tagged objects.
That keeps every failure message specific and every variant nameable.

## HTTP requests and responses

```ts
.request({
  method: "POST",
  path: "/orders",
  query: { expand: "items", tag: ["a", "b"] },
  headers: { Accept: "application/json", "X-Request-Id": regex(/^[0-9a-f-]{36}$/, "6f1c…") },
  body: { sku: string("SKU-1"), quantity: integer(1) },
})
.response({ status: 201, headers: { Location: regex(/^\/orders\/\d+$/, "/orders/42") }, body: { id: integer(42) } })
```

- **Method, path and status** take a plain value or a shape.
- **Header names** are case-insensitive: they are compared lower-cased. A header's value is a string, a
  number, a boolean or a shape. Values are compared exactly, so a provider that answers
  `Content-Type: application/json; charset=utf-8` does not match `"application/json"`. Use
  `regex(/^application\/json/, "application/json")` when a header may carry parameters.
- **A list of values** for a header or query parameter (`tag: ["a", "b"]`) means it is sent that many
  times, with those values in that order.
- **A header whose value is a comma-separated list**, such as `Accept` or `Cache-Control`, is
  `headerList("application/json", "text/plain")` (`header_list([...])` in Rust, `header_list(...)` in Ruby). It is compared element
  by element, however the provider splits it across lines.
- **Headers and query parameters you do not name are ignored.**
- **The body** is JSON unless you say otherwise.

### Bodies that are not JSON

`content(mediaType, document)` describes a body of any type the engine has a component for. The
document is the body as that component reads it:

| Type | The document |
|---|---|
| `application/json`, `application/*+json` | the JSON value (the default, so `json(...)` is only needed for clarity) |
| any other `text/*` | a string, or a shape such as `regex(...)` |
| `application/x-www-form-urlencoded` | an object of field names, each a list of values: `{ a: ["1"], b: ["two words"] }` |
| `application/xml`, `text/xml`, `*+xml` | the root element by name; in each element, attributes as `@name`, text as `#text`, and child elements by name, each a list |
| `application/yaml`, `text/yaml`, `*+yaml` | the YAML document: mappings as objects, sequences as lists, scalars as YAML 1.2 reads them, so `no` is a string. One document to a body |
| `multipart/*` | an object of part names, each a list of parts: `{ headers, filename, body }` |

```ts
body: content("text/plain", regex(/^OK \d+$/, "OK 1")),
```

A multipart example is in the TypeScript SDK's
[style guide](https://github.com/rholshausen/pact-janus/blob/main/sdks/typescript/STYLE.md#builder-ergonomics).
For a type with no built-in component, such as CSV or protobuf, declare the component that reads it:
see [Components and plugins](../more/components-and-plugins.md).

## Values generated fresh

Some values must be new every time: a UUID the client uses as an idempotency key, or an id the provider
creates. `generated(shape, generator, config?)` keeps the shape, and has the engine produce a fresh value
each time one is sent, while the contract records the example:

```ts
id: generated(integer(42), "pact:RandomInt", { min: 1, max: 1000 }),
requestId: generated(string("6f1c2c1e-…"), "pact:Uuid"),
```

On the consumer side, the mock fills a fresh value into each response it serves. On the provider side,
the verifier fills fresh values into each request it sends, after provider states are set up, so a path
can use the id a state handler returned:

```ts
.request({ method: "GET", path: generated("/orders/42", "pact:ProviderState", { expression: "/orders/${id}" }) })
```

The built-in generators are Pact's: `pact:RandomInt`, `pact:RandomDecimal`, `pact:RandomHexadecimal`,
`pact:RandomString`, `pact:RandomBoolean`, `pact:Regex`, `pact:Uuid`, `pact:Date`, `pact:Time`,
`pact:DateTime` and `pact:ProviderState`, configured as in Pact. A generator changes what is sent, never
what is accepted. `generated` wraps a single value; wrap the result in `optional` if the member may be
absent. Rust has `generated` and `generated_with` (with a configuration), and Ruby takes the
configuration as `generated(integer(42), "pact:RandomInt", min: 1, max: 1000)`.

## Paths with parameters

`pathTemplate("/orders/{id}", "/orders/42")` (`path_template` in Rust, and in Ruby
`path_template("/orders/{id}", example: "/orders/42")`) is a path matched against a
template, as OpenAPI writes one. It is most useful when [recording a provider shape](../sharing/provider-shapes.md).

## When a shape is refused

The engine checks an interaction when it is added, before any variant runs. A shape it cannot accept
(an example that does not match, `optional` on a list element, an unknown generator) fails the test with
an `interaction-invalid` error that names the interaction and lists each problem with a pointer to
where it is. The wording is the engine's, so it is the same in every SDK.
