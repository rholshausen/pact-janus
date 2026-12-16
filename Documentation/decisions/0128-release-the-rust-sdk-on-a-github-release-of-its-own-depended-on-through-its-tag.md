# 0128 — Release the Rust SDK on a GitHub release of its own, depended on through its tag

- **Status**: accepted
- **Date**: 2026-12-16
- **Plan tasks**: S6.1a5 (releasing the Rust SDK)
- **Evidence**: [ADR 0060](0060-release-each-sdk-as-files-on-a-github-release-of-its-own-and-fetch-its-pinned-engine.md);
  [ADR 0028](0028-change-files-decide-a-releases-version-and-merging-their-pull-request-releases.md)
  decision 8; [ADR 0124](0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md);
  `sdks/rust/release-check/`, which a crate outside the repository depending on the SDK by git at a
  commit, with no engine named and an empty cache, passed before this was merged

## Context

S6.1a5 releases the Rust SDK, and decides between files on a GitHub release, as ADR 0060 releases the
TypeScript and JVM SDKs, and crates.io, where a Rust user looks for a crate. Unlike Maven Central,
crates.io needs no credential that outlives a run: its trusted publishing trades the workflow's OIDC
token for a token that lasts minutes, which ADR 0028 decision 8 allows.

Three things weigh against crates.io now. A crate's name there is permanent: a version can be yanked,
but the name stays its owner's, and no rename moves it. The SDK incubates under a codename that is to be
renamed by one command ([ADR 0031](0031-rename-by-a-rehearsed-rewrite-and-read-persisted-identifiers-under-every-spelling.md)), and a name on crates.io is one the command cannot reach. And the SDK
graduates into pact-reference (ADR 0124), whose crates its maintainers publish, as ADR 0060 found for
npm: a 0.x published here under a name the graduated crate will not keep is one more package to retire.
A trusted publisher also cannot publish a crate's first version, which needs an API token a person holds.

Cargo, unlike npm and Gradle, cannot depend on a file by its URL. It can depend on a git repository at a
tag, reading the crate from the repository as it is at that tag, and lock the commit in `Cargo.lock`.
This repository is public, its history is about 14 MB, and the SDK is the only package in it named
`pact_janus`, so Cargo finds it there without a path.

## Decision

1. **The Rust SDK is released as ADR 0060 releases the others**: a GitHub release of its own, tagged
   `rust-sdk/v<version>`, from the `rust-sdk` knope package, whose version is `sdks/rust/Cargo.toml`'s
   and whose changelog is `sdks/rust/CHANGELOG.md`. `release-sdks.yml` builds it, checks it and publishes
   it as it does the others, and `knope prepare-release` refreshes `sdks/rust/Cargo.lock`. Its first
   release takes `--override-version rust-sdk=0.1.0`.
2. **A user depends on it through its tag**:
   `cargo add --dev pact_janus --git https://github.com/<repository> --tag rust-sdk/v<version>`. The tag
   is the release, and the release's notes say so.
3. **The release carries `pact_janus-<version>.crate`**, what `cargo package` writes and verifies by
   building it on its own, with `SHA256SUMS`, every file attested. It is the same sources, for a build
   that vendors its dependencies, and the bytes `cargo publish` would upload if the SDK moves to a
   registry. The crate's `include` keeps it to what a user's build reads: no tests, no release check.
4. **The release proves itself before it is published** (ADR 0060 decision 7). The SDK's suite runs
   against the engine its pin names (`JANUS_ENGINE_RELEASE=1`, which its tests now read as the others'
   do), with a Rust toolchain, since it is Rust. Then, on each operating system an engine is released
   for, `sdks/rust/release-check/`, copied out of the repository, adds the SDK by git at the commit about
   to be tagged, names no engine and has an empty engine cache, and runs a consumer test that records a
   contract and a provider test that verifies it. After publishing, the same check adds it by its tag.
5. **`publish = false` stays** in the SDK's manifest, so nothing publishes it to crates.io by mistake,
   as the TypeScript package stays `private`.
6. **An engine release runs the Rust SDK's suite against its new pin too**, and the pin's pull request
   gives the Rust SDK a change file, or a line in its waiting release's changelog, as it does the others.

## Alternatives considered

- **crates.io now, with trusted publishing.** It is where a Rust user looks, and `cargo add pact_janus`
  is shorter. But the name would outlive the codename and the graduation, and the first version needs a
  person's token. It stays the tripwire's answer.
- **The `.crate` alone, unpacked by the user into a path dependency.** It works with no git, but it is
  a download, a checksum and an extraction a user scripts, where a git tag is one line Cargo understands.
- **A Cargo registry of our own** (a sparse index on GitHub Pages pointing at the release's `.crate`).
  `cargo add --registry` would work with a version requirement, but every user configures the registry
  in `.cargo/config.toml`, and it is a second place a release lives, as ADR 0060 found for Maven.
- **A git dependency on `main`.** No version to say which one a pilot ran, and no changelog.

## Consequences

- A Rust pilot depends on a version with one line, and gets the engine it was tested with. `Cargo.lock`
  records the commit, so a build is repeatable, and `cargo vendor` vendors it.
- Cargo fetches this repository's history the first time, about 14 MB, and keeps it in its git cache.
  `cargo update -p pact_janus` does not move a tag; a user moves to a release by changing the tag.
- A git dependency resolves the SDK's own dependencies afresh, in the user's lockfile, as a registry
  dependency does; the SDK's lockfile governs only its own CI.
- Committed to: the tag `rust-sdk/v<version>` and the asset `pact_janus-<version>.crate`, which join
  S0.5's inventory of names the codename reaches.
- Tripwires: **a pilot cannot reasonably depend on a git repository** (a network that reaches crates.io
  and not GitHub, or a policy against git dependencies): the SDK moves to crates.io, with trusted
  publishing, under whatever name it will graduate with. **S6.1a graduates the SDK into
  pact-reference**: its releases here stop, `rust-sdk` leaves `knope.toml`, and this ADR is superseded.
