# Changelog

## [1.3.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.2.1...v1.3.0) (2026-12-10)


### Features

* add drift checks for the front-end contract ([#8](https://github.com/ByteLandTechnology/flow-music-mcp/issues/8)) ([cf6e306](https://github.com/ByteLandTechnology/flow-music-mcp/commit/cf6e306df84693d71095cb5416630dcb9a7f7385))
* **flow:** check the clip fields that jobs wait for ([#10](https://github.com/ByteLandTechnology/flow-music-mcp/issues/10)) ([20d5545](https://github.com/ByteLandTechnology/flow-music-mcp/commit/20d5545c0678546320f301f4da2712ea32fec2a2))


### Bug Fixes

* **build:** update serde_json to 1.0.157 for RUSTSEC-2026-0649 ([683d899](https://github.com/ByteLandTechnology/flow-music-mcp/commit/683d8997dc3277ef663ff034a45e40d51168782c))

## [1.2.1](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.2.0...v1.2.1) (2026-12-02)


### Bug Fixes

* **build:** update url to 2.5.9 for RUSTSEC-2026-0592 ([fc3d566](https://github.com/ByteLandTechnology/flow-music-mcp/commit/fc3d5660c83f206cdb59744913921c80e6456870))
* **flow:** delete spaces with the space id ([0c4f2ce](https://github.com/ByteLandTechnology/flow-music-mcp/commit/0c4f2ce44db3d4ae1ac1d291fabc59cc623e8d51))

## [1.2.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.1.0...v1.2.0) (2026-11-17)


### Features

* serve mcp over streamable http with an optional token ([77b4502](https://github.com/ByteLandTechnology/flow-music-mcp/commit/77b4502193e1d9509322e6f38c272f7e44635798))

## [1.1.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.0.0...v1.1.0) (2026-11-17)


### Features

* add instance lock and cross-platform process control ([e504116](https://github.com/ByteLandTechnology/flow-music-mcp/commit/e504116715c36c0e050b95c1b3b04a340dfdc340))
* **flow:** show a sign-in hint during cli login ([55a6950](https://github.com/ByteLandTechnology/flow-music-mcp/commit/55a69504869387e6d6c9571e93e8f07ce83ae83f))
* **xtask:** run windows clippy with cargo xwin when available ([e4dc6ff](https://github.com/ByteLandTechnology/flow-music-mcp/commit/e4dc6ffb51fa65a8fbed3532618e0eea23c56089))


### Bug Fixes

* **flow:** stop serve on ctrl-c without waiting for stdin ([a0ae1d0](https://github.com/ByteLandTechnology/flow-music-mcp/commit/a0ae1d0b5eab03bba1cc1bca62f7f68208ad54f3))

## [1.0.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v0.2.0...v1.0.0) (2026-11-17)


### ⚠ BREAKING CHANGES

* **flow:** add subcommands and validated runtime flags

### Features

* add google flow music mcp server ([e0e67a2](https://github.com/ByteLandTechnology/flow-music-mcp/commit/e0e67a26164c25becd92fd6a768b25d2b323ebaa))
* create music videos with direct tool calls ([f785ac7](https://github.com/ByteLandTechnology/flow-music-mcp/commit/f785ac7a4ae768b5e70c28641813c4bf5707eccb))
* **flow:** add subcommands and validated runtime flags ([5c96e8f](https://github.com/ByteLandTechnology/flow-music-mcp/commit/5c96e8f30d4397e857d8c4292e138f9117489ce4))
* wait for social videos and download them ([c817649](https://github.com/ByteLandTechnology/flow-music-mcp/commit/c817649e51a77ea153e8fa6176a5025bf1093d99))


### Bug Fixes

* correct session delete and space update api calls ([21658d0](https://github.com/ByteLandTechnology/flow-music-mcp/commit/21658d098b2d1febe5d7927c3d927c9182c145a1))
* **flow:** validate api paths and retry transient stream reads ([d9df229](https://github.com/ByteLandTechnology/flow-music-mcp/commit/d9df229a0924deffbc8efa7f2e5ab630d2783428))

## [0.2.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v0.1.0...v0.2.0) (2026-11-17)


### Features

* add google flow music mcp server ([e0e67a2](https://github.com/ByteLandTechnology/flow-music-mcp/commit/e0e67a26164c25becd92fd6a768b25d2b323ebaa))
* create music videos with direct tool calls ([f785ac7](https://github.com/ByteLandTechnology/flow-music-mcp/commit/f785ac7a4ae768b5e70c28641813c4bf5707eccb))
* wait for social videos and download them ([c817649](https://github.com/ByteLandTechnology/flow-music-mcp/commit/c817649e51a77ea153e8fa6176a5025bf1093d99))


### Bug Fixes

* correct session delete and space update api calls ([21658d0](https://github.com/ByteLandTechnology/flow-music-mcp/commit/21658d098b2d1febe5d7927c3d927c9182c145a1))
* **flow:** validate api paths and retry transient stream reads ([d9df229](https://github.com/ByteLandTechnology/flow-music-mcp/commit/d9df229a0924deffbc8efa7f2e5ab630d2783428))

## Changelog
