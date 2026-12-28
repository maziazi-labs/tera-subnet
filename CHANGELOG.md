# Changelog

## [1.2.0-rc.1](https://github.com/maziazi-labs/tera-subnet/compare/v1.1.1-rc.1...v1.2.0-rc.1) (2026-12-28)


### Features

* **validator:** take the sandbox image and the architecture from the task lock ([#159](https://github.com/maziazi-labs/tera-subnet/issues/159)) ([06b73ee](https://github.com/maziazi-labs/tera-subnet/commit/06b73ee1c0c0c0edc18cc6a2737c501754fe0da4))


### Bug Fixes

* **ci:** run the protected set check only on pull requests ([#161](https://github.com/maziazi-labs/tera-subnet/issues/161)) ([7876827](https://github.com/maziazi-labs/tera-subnet/commit/78768278281f6a4029e4f98004a2a07d29b27dd5)), refs [#158](https://github.com/maziazi-labs/tera-subnet/issues/158) [#129](https://github.com/maziazi-labs/tera-subnet/issues/129)
* **sidecar-client:** embed the committed schema in the test binary ([#162](https://github.com/maziazi-labs/tera-subnet/issues/162)) ([8d7b7bb](https://github.com/maziazi-labs/tera-subnet/commit/8d7b7bbe22ac0ff6efd1152b8fb49ad6302d9792))

## [1.1.1-rc.1](https://github.com/maziazi-labs/tera-subnet/compare/v1.1.0-rc.1...v1.1.1-rc.1) (2026-12-23)


### Bug Fixes

* **validator:** bound candidate concurrency and evaluation window ([#116](https://github.com/maziazi-labs/tera-subnet/issues/116)) ([96b0ec8](https://github.com/maziazi-labs/tera-subnet/commit/96b0ec8d4f10086dfc70489b51e80c761730c4f6))
* **validator:** the digests and the log of the skipped tier in the record ([#118](https://github.com/maziazi-labs/tera-subnet/issues/118)) ([4fd55d4](https://github.com/maziazi-labs/tera-subnet/commit/4fd55d4e839a46808edbcc612b26ff51f0dafbb3))
* **validator:** the owner exclusion, the size of the answer, and a corrupt average ([#113](https://github.com/maziazi-labs/tera-subnet/issues/113)) ([53a1865](https://github.com/maziazi-labs/tera-subnet/commit/53a1865e2ac3c469ecd533a537aed259e589ad06))
* **xtask:** find the repository root in the hooks of a linked worktree ([#124](https://github.com/maziazi-labs/tera-subnet/issues/124)) ([f5dae52](https://github.com/maziazi-labs/tera-subnet/commit/f5dae524ef3de467bf308d7d398810cff6272c8f))

## [1.1.0-rc.1](https://github.com/maziazi-labs/tera-subnet/compare/v1.0.0-rc.1...v1.1.0-rc.1) (2026-12-17)


### Features

* **measure:** the anchor measurement harness and the lock of the tasks ([#110](https://github.com/maziazi-labs/tera-subnet/issues/110)) ([90a6a0f](https://github.com/maziazi-labs/tera-subnet/commit/90a6a0f4c8c173462101de12d61eb4e3f48df60c)), refs [#109](https://github.com/maziazi-labs/tera-subnet/issues/109)
* **validator:** the weight setter hardening ([#106](https://github.com/maziazi-labs/tera-subnet/issues/106)) ([73d5c1a](https://github.com/maziazi-labs/tera-subnet/commit/73d5c1aa384bd0a069a7be29463acc3fed6166a9))


### Bug Fixes

* **ci:** trigger release assets and images on the release tag ([#108](https://github.com/maziazi-labs/tera-subnet/issues/108)) ([6849f36](https://github.com/maziazi-labs/tera-subnet/commit/6849f363f98baca4f430a5bae400698e075b1c1d))

## [1.0.0-rc.1](https://github.com/maziazi-labs/tera-subnet/compare/v0.3.0...v1.0.0-rc.1) (2026-12-15)


### Features

* **empirical:** the three-arm harness and the unified results schema ([#93](https://github.com/maziazi-labs/tera-subnet/issues/93)) ([fb47ea1](https://github.com/maziazi-labs/tera-subnet/commit/fb47ea12b517aec3a92e5725a636bbb1200859ba)), refs [#23](https://github.com/maziazi-labs/tera-subnet/issues/23)
* **validator:** miner client with SSRF limits, round runner ([#95](https://github.com/maziazi-labs/tera-subnet/issues/95)) ([04cae04](https://github.com/maziazi-labs/tera-subnet/commit/04cae042d5f35953e06115efab408ee3a05955bd))


### Bug Fixes

* **validator:** the addresses that hide an IPv4, the answer of another request, and the gate of a candidate that did not improve ([#104](https://github.com/maziazi-labs/tera-subnet/issues/104)) ([9d6a54c](https://github.com/maziazi-labs/tera-subnet/commit/9d6a54c73dab14aeeac1dc5b478cc10efce4ef18))


### Documentation

* **release:** reference pages, whitepaper, and 1.0.0 gate ([#105](https://github.com/maziazi-labs/tera-subnet/issues/105)) ([8ae34a4](https://github.com/maziazi-labs/tera-subnet/commit/8ae34a43f02b62784f81949e40ed7e9b5460db4e)), refs [#24](https://github.com/maziazi-labs/tera-subnet/issues/24) [#87](https://github.com/maziazi-labs/tera-subnet/issues/87)

## [0.3.0](https://github.com/maziazi-labs/tera-subnet/compare/v0.2.0...v0.3.0) (2026-12-14)


### Features

* **miner:** axum service, answer cache, strategies ([#86](https://github.com/maziazi-labs/tera-subnet/issues/86)) ([b8a7aeb](https://github.com/maziazi-labs/tera-subnet/commit/b8a7aeb5b8454ec28b8d4f6a8240c101847ffc06))
* **sandbox:** the image recipe, the container runner, the executors, and the measurement ([#91](https://github.com/maziazi-labs/tera-subnet/issues/91)) ([090d58f](https://github.com/maziazi-labs/tera-subnet/commit/090d58f6d0a1d6105959c2782625f2e8ba62dc77))
* **sql:** anonymizer and tera-finops CLI ([#90](https://github.com/maziazi-labs/tera-subnet/issues/90)) ([6adbd8f](https://github.com/maziazi-labs/tera-subnet/commit/6adbd8f98b965772f3e7cc55493468ed7e11e8ea))
* **sql:** the maintainability gate ([#81](https://github.com/maziazi-labs/tera-subnet/issues/81)) ([c9a1f85](https://github.com/maziazi-labs/tera-subnet/commit/c9a1f85126e712b42753a22c1fbd2bb39282366c))
* **tasks:** specs, parameter sampling, lock generator ([#85](https://github.com/maziazi-labs/tera-subnet/issues/85)) ([9a281e5](https://github.com/maziazi-labs/tera-subnet/commit/9a281e575268e335a5951db3965a322ab072a382))
* **validator:** the evaluator pipeline and the equivalence ([#92](https://github.com/maziazi-labs/tera-subnet/issues/92)) ([adc1103](https://github.com/maziazi-labs/tera-subnet/commit/adc110302fef1c87829dbf52faf7c4fee30fe4bb))
* **web:** benchmarks page, SQL diff panel, estimator ([#82](https://github.com/maziazi-labs/tera-subnet/issues/82)) ([77faa9a](https://github.com/maziazi-labs/tera-subnet/commit/77faa9a8eefc721ea86601de331e523c33081be2))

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
