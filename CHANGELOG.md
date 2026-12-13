# Changelog

## [0.2.0](https://github.com/maziazi-labs/tera-subnet/compare/v0.1.0...v0.2.0) (2026-12-13)


### Features

* **scoring:** the tiering, the moving average, the weight vector, and the champion ([#79](https://github.com/maziazi-labs/tera-subnet/issues/79)) ([4ef8eab](https://github.com/maziazi-labs/tera-subnet/commit/4ef8eaba138bd5c2de598bd2a3d414df6bc260c3))


### Bug Fixes

* **build:** the workspace resolves after the 0.1.0 release ([#73](https://github.com/maziazi-labs/tera-subnet/issues/73)) ([5fdaaa4](https://github.com/maziazi-labs/tera-subnet/commit/5fdaaa4a39a4dce89ffad797f64b6f3a167431e5))

## 0.1.0 (2026-12-13)


### Features

* **core:** wire types, error codes, constants, schemas, stub crates ([#40](https://github.com/maziazi-labs/tera-subnet/issues/40)) ([32a2255](https://github.com/maziazi-labs/tera-subnet/commit/32a2255d37535c0ccce730d27f5a1063e8dcd85f))
* **scoring:** de-duplication factor and in-cluster lottery ([#57](https://github.com/maziazi-labs/tera-subnet/issues/57)) ([81fb219](https://github.com/maziazi-labs/tera-subnet/commit/81fb219cd027cfe472c7edcb83dbbe8ec3eda00c))
* **scoring:** gate, penalties, raw score ([#49](https://github.com/maziazi-labs/tera-subnet/issues/49)) ([79736af](https://github.com/maziazi-labs/tera-subnet/commit/79736af86b8aaa6304f8dc8782e9e4992dd22756))
* **sidecar:** five-command sidecar, Rust client, FakeSidecar ([#41](https://github.com/maziazi-labs/tera-subnet/issues/41)) ([977c748](https://github.com/maziazi-labs/tera-subnet/commit/977c74809099be7b32f687251e4d3284ffef048a))
* **skeleton:** echo miner, minimal validator round, weights on testnet ([#45](https://github.com/maziazi-labs/tera-subnet/issues/45)) ([1a12cdb](https://github.com/maziazi-labs/tera-subnet/commit/1a12cdbd418ac33c67285207da8e55a6e6eda3bc))
* **sql:** canonical hash of SQL text and plan shape ([#13](https://github.com/maziazi-labs/tera-subnet/issues/13)) ([#68](https://github.com/maziazi-labs/tera-subnet/issues/68)) ([4eae77c](https://github.com/maziazi-labs/tera-subnet/commit/4eae77cafc2410bf426815154418ad8db9a47469))
* **sql:** the pg_query guard, the index rules, and the renderer ([#50](https://github.com/maziazi-labs/tera-subnet/issues/50)) ([c4b14b0](https://github.com/maziazi-labs/tera-subnet/commit/c4b14b016be28af406064e56f3139dd6360bc16b))
* **web:** astro scaffold, tokens, routes with fixtures ([#39](https://github.com/maziazi-labs/tera-subnet/issues/39)) ([672ba34](https://github.com/maziazi-labs/tera-subnet/commit/672ba34f5fc06c7ee1b110817840b78c48cf2f08))
* **web:** the network page with the live and the snapshot modes ([#43](https://github.com/maziazi-labs/tera-subnet/issues/43)) ([3a4a74d](https://github.com/maziazi-labs/tera-subnet/commit/3a4a74dce88a1be18130a2d7bd12775a9da8a81e))


### Bug Fixes

* **chain:** the live check starts the miner and reads the SDK 11 metagraph ([#65](https://github.com/maziazi-labs/tera-subnet/issues/65)) ([be7d1fb](https://github.com/maziazi-labs/tera-subnet/commit/be7d1fb5293ba94c7a100e25ff1cd65840cc370d))
* **ci:** the protected check accepts a change that the owner approved ([#48](https://github.com/maziazi-labs/tera-subnet/issues/48)) ([d90e025](https://github.com/maziazi-labs/tera-subnet/commit/d90e025bbe94a323f2fb0660665a8a48daa09ffe))


### Continuous Integration

* **release:** reset the manifest to 0.0.0 for the first release ([eb2a1da](https://github.com/maziazi-labs/tera-subnet/commit/eb2a1da5d6d5b0c86642f966d6430b2beae9f6e9))

## 1.0.0 (2026-12-13)


### Features

* **core:** wire types, error codes, constants, schemas, stub crates ([#40](https://github.com/maziazi-labs/tera-subnet/issues/40)) ([32a2255](https://github.com/maziazi-labs/tera-subnet/commit/32a2255d37535c0ccce730d27f5a1063e8dcd85f))
* **scoring:** gate, penalties, raw score ([#49](https://github.com/maziazi-labs/tera-subnet/issues/49)) ([79736af](https://github.com/maziazi-labs/tera-subnet/commit/79736af86b8aaa6304f8dc8782e9e4992dd22756))
* **sidecar:** five-command sidecar, Rust client, FakeSidecar ([#41](https://github.com/maziazi-labs/tera-subnet/issues/41)) ([977c748](https://github.com/maziazi-labs/tera-subnet/commit/977c74809099be7b32f687251e4d3284ffef048a))
* **skeleton:** echo miner, minimal validator round, weights on testnet ([#45](https://github.com/maziazi-labs/tera-subnet/issues/45)) ([1a12cdb](https://github.com/maziazi-labs/tera-subnet/commit/1a12cdbd418ac33c67285207da8e55a6e6eda3bc))
* **sql:** the pg_query guard, the index rules, and the renderer ([#50](https://github.com/maziazi-labs/tera-subnet/issues/50)) ([c4b14b0](https://github.com/maziazi-labs/tera-subnet/commit/c4b14b016be28af406064e56f3139dd6360bc16b))
* **web:** astro scaffold, tokens, routes with fixtures ([#39](https://github.com/maziazi-labs/tera-subnet/issues/39)) ([672ba34](https://github.com/maziazi-labs/tera-subnet/commit/672ba34f5fc06c7ee1b110817840b78c48cf2f08))
* **web:** the network page with the live and the snapshot modes ([#43](https://github.com/maziazi-labs/tera-subnet/issues/43)) ([3a4a74d](https://github.com/maziazi-labs/tera-subnet/commit/3a4a74dce88a1be18130a2d7bd12775a9da8a81e))


### Bug Fixes

* **ci:** the protected check accepts a change that the owner approved ([#48](https://github.com/maziazi-labs/tera-subnet/issues/48)) ([d90e025](https://github.com/maziazi-labs/tera-subnet/commit/d90e025bbe94a323f2fb0660665a8a48daa09ffe))
