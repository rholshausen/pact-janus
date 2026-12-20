# Can I deploy? janus check

`janus check` decides whether a consumer can be deployed against a provider, from documents that already
exist: the consumer's contracts, the provider's [shapes](provider-shapes.md), and verification results.
It never contacts the provider, so it runs in seconds, anywhere.

For each consumer and provider pair it asks: **can the provider send anything this consumer has not
tested?**

## Running it

```sh
janus check contracts/ --provider-shape shapes/
```

```text
✗ web-app is not compatible with order-service
  interaction 'a request for an order', response body $.items:
    provider may produce an empty list, or up to 3 items
    consumer has only tested at least one item
  interaction 'a request for an order', response body $.shippedAt:
    provider may produce exactly '2026-07-30T09:00:00Z', or absent
    consumer has only tested strings matching '^(?:\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z)$', always present
  interaction 'a request for an order', response body $.status:
    provider may produce: 'CANCELLED' | 'PENDING' | 'SHIPPED'
    consumer has only tested exactly 'SHIPPED'
  verification: no result supplied
  ! no verification result was supplied for this pair; a contract nobody replayed is not a passing one
  ! 3 decided findings: the provider may produce what this consumer has not tested
  => WARN: web-app -> order-service

WARN: 0 pairs blocked, 1 warned, 0 passed — policy on-finding warn, on-review warn, exemptions as of 2026-12-20
```

Each **finding** names an interaction and a place in it, what the provider may produce there, and what the
consumer tested. Here the provider can send a cancelled order, an order with no items, and an order with
no shipping date, and this consumer has tested none of them.

The check reads v1–v4 pacts too. A pact records one example per interaction, so its findings are noisier
(`exactly 'SHIPPED'` above, where a contract with `anyOf("PENDING", "SHIPPED")` would say so), but a
provider can check consumers that have not moved yet.

Extra members a provider sends are never findings: a consumer ignores members it does not name.

## Adding verification

A contract that was never verified is not a passing one. Pass `janus verify`'s results:

```sh
janus verify contracts/ --provider-url http://localhost:8080 --output json > verification.json
janus check contracts/ --provider-shape shapes/ --verification verification.json
```

The report then carries both halves for each pair: whether the contract was verified, and what the
provider may send beyond it.

## Findings and reviews

| Kind | Meaning | Governed by |
|---|---|---|
| **finding** | the check decided the provider may send something the consumer has not tested | `on-finding` |
| **review** | the check could not decide (two different regular expressions, say) and a person should look | `on-review` |

Both default to **warn**: the report says so, and the exit code is `0`. Set either to **block** to fail
the build:

```sh
janus check contracts/ --provider-shape shapes/ --verification verification.json --on-finding block
```

| Exit | Meaning |
|---|---|
| `0` | can deploy, possibly with warnings |
| `1` | something blocked |
| `2` | the command could not run |

## Policy

A policy file sets the severities, and **exemptions** for findings you have decided to accept:

```yaml
on-finding: block
on-review: warn
exemptions:
  - path: response.body.status
    reason: "CANCELLED orders are filtered out upstream; tracked in ORD-451"
    expires: "2027-03-01"
  - consumer: legacy-billing-sync
    reason: "reads only the order id; retiring in Q2"
```

```sh
janus check contracts/ --provider-shape shapes/ --policy janus-policy.yaml
```

An exemption selects by `consumer`, `interaction` (`{ description, states }`), `path`, or provenance, and
needs a `reason`. One with an `expires` date stops applying after it (`--as-of` judges expiry against
another date). One without is reported, so a permanent exemption is a visible decision.

A policy can also treat each kind of provider shape differently. A derived shape says what an OpenAPI
document allows, which can be much wider than what the provider sends, so you might block on recorded
findings and only warn on derived ones:

```yaml
on-finding: block
provenance:
  derived: { on-finding: warn }
```

The order of precedence is: the defaults, then the policy file, then `--on-finding` and `--on-review`.

## Exclusions

A consumer that [excluded](../consumer-tests/variants.md#excluding-combinations-that-cannot-happen) a
combination of variants recorded why. Where that leaves a field untested in combination, the report shows
the exclusion and its reason beside the field, as advice, without blocking.

## Components

Some shapes are compared by a component, a CSV column for example. Pass the same configuration file as
`janus verify` with `--config verifier.janus.yaml`, so they are compared as the component says, rather
than left for review.

## With a broker

`janus check --broker-url <url> --provider-version <v>` (or `--provider-branch <b>`) fetches each
provider's shape from the broker, and `--publish` publishes each report beside it. This needs a broker that
stores provider shapes (see [Using a Pact Broker](pact-broker.md#provider-shapes-and-the-broker)).
