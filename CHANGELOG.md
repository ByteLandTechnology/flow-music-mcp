# Changelog

## [1.7.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.6.0...v1.7.0) (2026-12-21)


### Features

* **flow:** let the runtime own all front-end details ([880b633](https://github.com/ByteLandTechnology/flow-music-mcp/commit/880b6337c50522aa8d3a6984754a1b043f183810))

## [1.6.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.5.0...v1.6.0) (2026-12-20)


### Features

* load signed browser runtime packages without a release ([1462c75](https://github.com/ByteLandTechnology/flow-music-mcp/commit/1462c758070690914159f23cc4fb34439a9105c5))
* trust the runtime release key ([c682470](https://github.com/ByteLandTechnology/flow-music-mcp/commit/c68247064bed331afddbb8943d2031dcc5894f5e))

## [1.5.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.4.1...v1.5.0) (2026-12-17)


### Features

* **flow:** use the site default model and Lyria 4 song plans ([704fcc4](https://github.com/ByteLandTechnology/flow-music-mcp/commit/704fcc4779657ef587e791c897619b5db4c95a84))

## [1.4.1](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.4.0...v1.4.1) (2026-12-13)


### Bug Fixes

* **flow:** accept a null action in the tools that read it as an enum ([5dff942](https://github.com/ByteLandTechnology/flow-music-mcp/commit/5dff9428f3acc7e3e64db5f4804b5e4d79325a6c))

## [1.4.0](https://github.com/ByteLandTechnology/flow-music-mcp/compare/v1.3.0...v1.4.0) (2026-12-13)


### Features

* check the model name against the live model list ([e8572ee](https://github.com/ByteLandTechnology/flow-music-mcp/commit/e8572ee302140d41b9ea8221b7ef41b8b2f3d89c))


### Bug Fixes

* **flow:** accept a CDP reply of up to 64 MiB ([dc91c6d](https://github.com/ByteLandTechnology/flow-music-mcp/commit/dc91c6d67f4f933c46d08331e0c69b5e3815741a))
* **flow:** check the download format before a job starts ([b24e2c9](https://github.com/ByteLandTechnology/flow-music-mcp/commit/b24e2c9e0ccd5c6fb1875ba23d24d40ec5c0f375))
* **flow:** download API files in chunks ([cf71b35](https://github.com/ByteLandTechnology/flow-music-mcp/commit/cf71b351f99bb59d145552f68f6b805cfa90b3fb))
* **flow:** keep the queue worker alive after a job panic ([74e8ed6](https://github.com/ByteLandTechnology/flow-music-mcp/commit/74e8ed6209ec9a8a75d836ddc372b6ceb0818de1))
* **flow:** limit each download read, not the full transfer ([1df706b](https://github.com/ByteLandTechnology/flow-music-mcp/commit/1df706bbcf80a0e79802b661449507d56b5f32a4))
* **flow:** read API files with the default stream reader ([1637dd3](https://github.com/ByteLandTechnology/flow-music-mcp/commit/1637dd3334ecc60be994522750ba8c832335ffad))
* **flow:** report a page load that fails ([5ece3b3](https://github.com/ByteLandTechnology/flow-music-mcp/commit/5ece3b39794add3785208c69114cec01246e2e23))
* **flow:** report failures that the code ignored ([fc0f262](https://github.com/ByteLandTechnology/flow-music-mcp/commit/fc0f2625a81907349187b96d87122635167ec1a4))
* **flow:** show the full cause of each tool error ([0f76d31](https://github.com/ByteLandTechnology/flow-music-mcp/commit/0f76d31bf413e4b46868005317fc70b596ff867f))
* give the pending answer when the inline time limit ends ([25a18f6](https://github.com/ByteLandTechnology/flow-music-mcp/commit/25a18f603778ffec381f1cccb3767e3d61b52465))
* keep a result that arrives at the inline time limit ([45d1e04](https://github.com/ByteLandTechnology/flow-music-mcp/commit/45d1e047833fc65968b8458e0fdfd7b26d7d590d))
* keep the result of a tool call that continues ([04ea0a0](https://github.com/ByteLandTechnology/flow-music-mcp/commit/04ea0a022bd515aec03935f7931dc6aac50b6c93))
* use the system proxy for direct downloads ([b0f050d](https://github.com/ByteLandTechnology/flow-music-mcp/commit/b0f050d1913caf47f9ee785b1375cca01bc19ae0))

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
