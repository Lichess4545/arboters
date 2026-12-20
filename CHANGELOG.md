# Changelog

Rendered by [git-cliff](https://git-cliff.org) from the conventional commits
behind each tag. `release` rewrites this file in full on every release, so an
edit made here is lost — edit the commit messages instead.

## v0.6.1 — 2026-12-20

### Fixes

- **accounts**: show and fill each account's league-site link ([#50](https://github.com/Lichess4545/arboters/pull/50)) ([c9b35d9](https://github.com/Lichess4545/arboters/commit/c9b35d92f47c4d0a254066a4e1906feff467a6fb))

### Tooling

- **deploy**: deploy production 0.6.0 ([b5ee87b](https://github.com/Lichess4545/arboters/commit/b5ee87b94a3dd5954c2cc14870cc264667174b53))

## v0.6.0 — 2026-12-20

### Features

- **commands**: answer help with a table of contents ([#47](https://github.com/Lichess4545/arboters/pull/47)) ([2caef1d](https://github.com/Lichess4545/arboters/commit/2caef1d0e4cb2d4a90adc442fb455ffc3f380f69))
- **accounts**: list the leagues with their rules ([#48](https://github.com/Lichess4545/arboters/pull/48)) ([0203b90](https://github.com/Lichess4545/arboters/commit/0203b909f85f7cfdf54ea8b6bcd7f9904eddbd1e))
- **accounts**: keep linked accounts in sync with heltour ([#46](https://github.com/Lichess4545/arboters/pull/46)) ([642eb39](https://github.com/Lichess4545/arboters/commit/642eb39cd0f230b3310524ae807507895d90b9bd))

### Tooling

- **deploy**: deploy production 0.5.0 ([384657a](https://github.com/Lichess4545/arboters/commit/384657a68c75cc2972e96f4762250fc012a219c3))

## v0.5.0 — 2026-12-20

### Features

- **breaking** — **accounts**: forbid unlinking unless a league allows it ([#41](https://github.com/Lichess4545/arboters/pull/41)) ([0ae5dcd](https://github.com/Lichess4545/arboters/commit/0ae5dcda15738dead1b1af6a8c72de4b03eb2b8b))
- **accounts**: link one account in every shared league ([#42](https://github.com/Lichess4545/arboters/pull/42)) ([35d7859](https://github.com/Lichess4545/arboters/commit/35d78597d3d61c6e72c90f73964d482dab4bb899))
- **accounts**: theme the account page in Lichess colours ([#43](https://github.com/Lichess4545/arboters/pull/43)) ([b5c311d](https://github.com/Lichess4545/arboters/commit/b5c311db2f1bfc88111f3b1278b9767e526fd471))
- **accounts**: let only one person link each Lichess account ([#44](https://github.com/Lichess4545/arboters/pull/44)) ([926ddd2](https://github.com/Lichess4545/arboters/commit/926ddd20e10b10dd9ca5150d536f1e2011acbee9))

### Tooling

- **deploy**: deploy production 0.4.0 ([2f529dd](https://github.com/Lichess4545/arboters/commit/2f529ddd06a08d88b9c312680243bd24383ae6b5))

## v0.4.0 — 2026-12-20

### Features

- **accounts**: let moderators set per-league account rules ([#40](https://github.com/Lichess4545/arboters/pull/40)) ([65b7596](https://github.com/Lichess4545/arboters/commit/65b7596af9f16794704b8b84e527ac9d35215860))

### Tooling

- **deploy**: deploy production 0.3.0 ([37bde0d](https://github.com/Lichess4545/arboters/commit/37bde0d17858c6f3d57533609db59768b055fb63))

## v0.3.0 — 2026-12-20

### Features

- **accounts**: link a Lichess account per league ([#35](https://github.com/Lichess4545/arboters/pull/35)) ([6f8f121](https://github.com/Lichess4545/arboters/commit/6f8f121e945897087c205b002c4a3a7d13ca0335))
- **accounts**: link accounts by signing in with Lichess ([#33](https://github.com/Lichess4545/arboters/pull/33)) ([cfa3df9](https://github.com/Lichess4545/arboters/commit/cfa3df9d394fe6cde3a943b156d9c5324592e886))
- **league_channels**: register channels and topics with leagues ([#37](https://github.com/Lichess4545/arboters/pull/37)) ([2105598](https://github.com/Lichess4545/arboters/commit/2105598e74dc4c5e6f33b772cf395081528aa29d))
- **scheduling**: schedule games from chat ([#34](https://github.com/Lichess4545/arboters/pull/34)) ([9e2f28a](https://github.com/Lichess4545/arboters/commit/9e2f28a4f16740ef6a21f469850128b28066e337))
- **subscriptions**: tell subscribers when a game is scheduled ([#38](https://github.com/Lichess4545/arboters/pull/38)) ([3ac076c](https://github.com/Lichess4545/arboters/commit/3ac076c50aa5f8cc17151b9dd489fd8f1eecdffe))

### Tooling

- **deploy**: deploy production 0.2.0 ([9a70556](https://github.com/Lichess4545/arboters/commit/9a7055693b09e89b063292c1b195ae99a5b6a132))

## v0.2.0 — 2026-12-14

### Features

- build Lichess links from the configured site ([#13](https://github.com/Lichess4545/arboters/pull/13)) ([011dfb4](https://github.com/Lichess4545/arboters/commit/011dfb4bede510570f1302bf8a287429d1bc45e8))
- check Postgres, Heltour, Lichess and Zulip from a HealthCheck actor ([677c4aa](https://github.com/Lichess4545/arboters/commit/677c4aaffe396af7d902952e7530c1b5fb7fa5fa))
- report to heltour only when ARBOTERS_LEAGUE_GAMES__REPORT is true ([#16](https://github.com/Lichess4545/arboters/pull/16)) ([38a99a8](https://github.com/Lichess4545/arboters/commit/38a99a8459a8d9dfb80a870c590130c151ab52cd))
- **breaking** — require Zulip settings to run ([#17](https://github.com/Lichess4545/arboters/pull/17)) ([7ab3820](https://github.com/Lichess4545/arboters/commit/7ab3820464e5a7eb6f5d38d3b430e04c4bf9a4f9))
- **game_monitor**: watch fixtures and publish game events ([#25](https://github.com/Lichess4545/arboters/pull/25)) ([4beaae7](https://github.com/Lichess4545/arboters/commit/4beaae7a4b391f6dec9599f502a315c41ff6f2db))
- link signups ([#31](https://github.com/Lichess4545/arboters/pull/31)) ([0e5be26](https://github.com/Lichess4545/arboters/commit/0e5be26cee16b6f8258d8c4ef8b3daf21b909b15))

### Fixes

- silent mentions in pairing format ([#10](https://github.com/Lichess4545/arboters/pull/10)) ([33adf5d](https://github.com/Lichess4545/arboters/commit/33adf5d9ec3d66467a3293f24d30c061330275e1))

### Refactoring

- rename chat NotificationTarget to Conversation and Notification to OutgoingMessage ([#14](https://github.com/Lichess4545/arboters/pull/14)) ([0d75fe5](https://github.com/Lichess4545/arboters/commit/0d75fe5fa709c26372012f1293345035f9903c4c))
- **zulip**: move all zulip api usage nto zulip/api.rs (which ensures all calls are bound to timeouts), remove zulip-api dep ([#21](https://github.com/Lichess4545/arboters/pull/21)) ([aef340f](https://github.com/Lichess4545/arboters/commit/aef340fa65c323d0ea6b35cade1666dbabf3c425))
- name every settings type Config in its module's config.rs ([#19](https://github.com/Lichess4545/arboters/pull/19)) ([f7c580f](https://github.com/Lichess4545/arboters/commit/f7c580f0b7c9bce04c57fd58a286bb6b50c478b5))
- **subscriptions**: fewer queries, fewer dependencies, shorter tests ([#24](https://github.com/Lichess4545/arboters/pull/24)) ([3fcfbc8](https://github.com/Lichess4545/arboters/commit/3fcfbc8c9f8e5d0bf368af57a071b8860d3649a0))
- **lichess**: ask Lichess only through lichess::Api ([#28](https://github.com/Lichess4545/arboters/pull/28)) ([63ac67e](https://github.com/Lichess4545/arboters/commit/63ac67efec5ce3c756ba94f280cc1cd38442ab12))
- **commands**: route every command through one Commands actor, providing a central synchronous location for command parsing ([#30](https://github.com/Lichess4545/arboters/pull/30)) ([4c8227a](https://github.com/Lichess4545/arboters/commit/4c8227a0e484444c2137805db3787a27aa39752f))

### Tests

- use example.com Zulip hosts in tests ([#20](https://github.com/Lichess4545/arboters/pull/20)) ([c196ab1](https://github.com/Lichess4545/arboters/commit/c196ab1b40000f596d9bd0765422f5f4225b2b6f))
- use wiremock for fake heltour, Lichess and Zulip servers ([#22](https://github.com/Lichess4545/arboters/pull/22)) ([e2d3d4a](https://github.com/Lichess4545/arboters/commit/e2d3d4a6e4b90c934f37a94368f9f05e3c7f6b6f))

## v0.1.0 — 2026-10-29

### Features

- scaffold arboters with devenv, env config, and domain contracts ([8a76fa1](https://github.com/Lichess4545/arboters/commit/8a76fa1ff28a9a9a98d0770906172538d75f1bf2))
- add game monitor and notifier actors with kube probes and OTLP telemetry ([0adf764](https://github.com/Lichess4545/arboters/commit/0adf764f0e4203cb106dd5132a84bf57199d777d))

### Fixes

- **deploy**: keep render-manifests stdout to the manifests on a cold kcl cache ([#2](https://github.com/Lichess4545/arboters/pull/2)) ([970dfe4](https://github.com/Lichess4545/arboters/commit/970dfe45c6d28759d93915ba6eb1c7706b5aeef5))
- link games at lichess.org/game/<id> ([#3](https://github.com/Lichess4545/arboters/pull/3)) ([c53901a](https://github.com/Lichess4545/arboters/commit/c53901a2acae3ba80a1af7968ba98af6c17d6914))

### Documentation

- track open work in TODO.md ([6b752e7](https://github.com/Lichess4545/arboters/commit/6b752e78616fdc40a8f5a5dea8b7e6f092b8754c))
- add naming, newtype, and testing rules to AGENTS.md ([360f619](https://github.com/Lichess4545/arboters/commit/360f61971cb3a42fdf8cc3ee34ae1bc1cfc1cfc7))
- Add a README.md and an AI_POLICY.md ([#4](https://github.com/Lichess4545/arboters/pull/4)) ([f1852f7](https://github.com/Lichess4545/arboters/commit/f1852f7b0f1132f8a956678b461abd10d86edd59))

### Tooling

- build, release, and deploy arboters as a nix container on kubernetes ([2406460](https://github.com/Lichess4545/arboters/commit/24064605c207472e09fceced17e2335a55c9d11c))
- inject Zulip secrets with secretspec and add run-on-zulip and subscribe scripts ([fd3488a](https://github.com/Lichess4545/arboters/commit/fd3488a3d525d4e3e5c27104ae9661cf1bd3f570))
- drop the subscribe dev script ([#1](https://github.com/Lichess4545/arboters/pull/1)) ([cebca3f](https://github.com/Lichess4545/arboters/commit/cebca3fcde79fab7d7b2c449d176520faffbe365))

