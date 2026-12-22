# 0141 — Release the Ruby SDK on a GitHub release of its own, depended on through its tag

- **Status**: accepted
- **Date**: 2026-12-22
- **Plan tasks**: S6.1b5 (releasing the Ruby SDK)
- **Evidence**: [ADR 0060](0060-release-each-sdk-as-files-on-a-github-release-of-its-own-and-fetch-its-pinned-engine.md);
  [ADR 0128](0128-release-the-rust-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md);
  [ADR 0139](0139-incubate-a-ruby-sdk-that-spawns-the-engine-with-bindings-the-pipeline-renders-as-views-over-a-hash.md);
  `sdks/ruby/release-check/`, which a bundle outside the repository depending on the SDK by git at a commit,
  and one installing the `.gem`, passed on Ruby 3.2 and 3.4 with no engine named and an empty cache

## Context

The Ruby SDK incubates here under a codename and graduates into pact-ruby, so what kept the others off a
registry (ADR 0060, ADR 0128) keeps it off RubyGems: a name there is permanent, and both the rename and the
graduation would leave it behind. RubyGems also has trusted publishing, so it is not a credential that decides.

Bundler, like Cargo, cannot depend on a gem by a file's URL, and can on a git repository at a tag. Trying it on
this repository found three things:

- **Bundler does not find the gem by itself.** It looks for a gemspec at a repository's root and one directory
  down, and this one is at `sdks/ruby/`. It needs `glob:`.
- **It checks out the whole repository**, about 43 MB with its git cache, under the bundle's directory. The
  longest path here, an ADR's, is 150 characters, and Windows allows a path 260 unless git is told otherwise
  (`core.longpaths`). A bundle's own directories take about 100.
- **knope applies only the last of two patterns for one file**, and the SDK's `Gemfile.lock` names the gem's
  version twice. A release prepared with one of them stale fails, since CI installs from the lockfile frozen.

## Decision

1. **The Ruby SDK is released as ADR 0060 releases the others**: a GitHub release of its own, tagged
   `ruby-sdk/v<version>`, from the `ruby-sdk` knope package, whose version is
   `sdks/ruby/lib/pact_janus/version.rb`'s and whose changelog is `sdks/ruby/CHANGELOG.md`. One pattern finds
   both of the lockfile's lines. Its first release takes `--override-version ruby-sdk=0.1.0`.
2. **A user depends on it through its tag**:
   `gem "pact_janus", git: "https://github.com/<repository>", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec"`.
3. **The release carries `pact_janus-<version>.gem`**, what `gem build` writes, with `SHA256SUMS`, every file
   attested: for a bundle that keeps its gems in `vendor/cache`, or a gem server of the user's own.
4. **The release proves itself before it is published** (ADR 0060 decision 7). The SDK's suite runs against the
   engine its pin names, on the oldest Ruby it supports, with no Rust toolchain. `sdks/ruby/release-check/`,
   copied out of the repository, then runs a consumer and a provider test under RSpec and a consumer test under
   Minitest, with no engine named and an empty cache: once with the `.gem`, which nothing else would read, and
   on each operating system with the SDK by git at the commit about to be tagged. After publishing, it
   depends on it by its tag.
5. **`allowed_push_host` stays a host that does not exist**, so `gem push` refuses to publish it by mistake.
6. **No path in the repository is longer than 150 characters**, which CI checks, so that a bundle can be
   installed on Windows without changing git's settings, in all but a deep directory.
7. **An engine release gives the Ruby SDK's next release a change file**, or a line in its waiting release's
   changelog, as it does the others'. It already ran the SDK's suite against its new pin.

## Alternatives considered

- **RubyGems now, with trusted publishing.** `gem "pact_janus"` is what a Ruby user expects to write. The name
  would outlive the codename and the graduation. It stays the tripwire's answer.
- **A gemspec at the repository's root**, so that no `glob:` is needed. The root is the engine's, and the line
  is copied from a release's notes, not written from memory.
- **A gem source of our own** on GitHub Pages. `source:` would then work with a version requirement, and check
  out nothing. It is a second place a release lives, as ADR 0060 found for Maven, and an index to keep.
- **The `.gem` alone, installed with `gem install`.** Bundler does not see how it came to be there, so another
  machine's `bundle install` would look for it on RubyGems, where the name is anybody's to take.

## Consequences

- A Ruby pilot depends on a version with one line, and gets the engine it was tested with. `Gemfile.lock`
  records the commit, so a build is repeatable, and `bundle update` does not move a tag.
- **A Gemfile that names the gem without its `git:` asks RubyGems for it**, and nobody holds that name there
  today. The release's notes, the README and the guide say not to.
- An ADR's file name has a limit, which the longest today is at.
- Committed to: the tag `ruby-sdk/v<version>` and the asset `pact_janus-<version>.gem`, which join S0.5's
  inventory of names the codename reaches.
- Tripwires: **a pilot cannot reasonably depend on a git repository**, or its checkout costs more than it is
  worth: the SDK moves to RubyGems under whatever name it will graduate with. **S6.1b graduates the SDK into
  pact-ruby**: its releases here stop, `ruby-sdk` leaves `knope.toml`, and this ADR is superseded.
