# Changelog

Rendered by [git-cliff](https://git-cliff.org) from the conventional commits
behind each tag. `release` rewrites this file in full on every release, so an
edit made here is lost — edit the commit messages instead.

## v0.10.0 — 2026-12-27

### Features

- **responses**: answer only when tagged with when-tagged ([#88](https://github.com/Lichess4545/arboters/pull/88)) ([5219031](https://github.com/Lichess4545/arboters/commit/52190310c65d393e3c212806eb0c4fa31a7ce585))
- show player names in replies as silent mentions ([#89](https://github.com/Lichess4545/arboters/pull/89)) ([f2fafa4](https://github.com/Lichess4545/arboters/commit/f2fafa4355df35a9005ee474c3c3b41a6e9fea86))

## v0.9.1 — 2026-12-26

### Fixes

- **zulip**: log why a saved response's message or topic cannot be read ([#86](https://github.com/Lichess4545/arboters/pull/86)) ([13e2ff0](https://github.com/Lichess4545/arboters/commit/13e2ff00ad4cb46c882fb618ec532cb041e820be))

## v0.9.0 — 2026-12-26

### Features

- better live responses ([#85](https://github.com/Lichess4545/arboters/pull/85)) ([f90cbfc](https://github.com/Lichess4545/arboters/commit/f90cbfc2644c72417bc3ec2c868ffee72ac5c6db))

### Tests

- **accounts**: test the shared-account rule once per path ([#82](https://github.com/Lichess4545/arboters/pull/82)) ([e76020d](https://github.com/Lichess4545/arboters/commit/e76020d4363c78c2766897cb992ffb3ad03db6f0))

## v0.8.1 — 2026-12-21

### Fixes

- **heltour**: heltour only needs the shared account linked ([#81](https://github.com/Lichess4545/arboters/pull/81)) ([ce3726e](https://github.com/Lichess4545/arboters/commit/ce3726e2f3bdff46f8821536cc21707242798e3f))

## v0.8.0 — 2026-12-21

### Features

- adding prometheus metrics ([#79](https://github.com/Lichess4545/arboters/pull/79)) ([69fb346](https://github.com/Lichess4545/arboters/commit/69fb346393e0d3712bb087a452aa0eaaad71db51))
- signup reactions ([#80](https://github.com/Lichess4545/arboters/pull/80)) ([22a22ea](https://github.com/Lichess4545/arboters/commit/22a22ea6eb46ffa9ffc04911663c88e960e5b771))

### Documentation

- **agents**: put isolation first and keep AGENTS.md to an index ([#67](https://github.com/Lichess4545/arboters/pull/67)) ([130331d](https://github.com/Lichess4545/arboters/commit/130331daf63501ff3bd75356294e213e4551a6fe))
- **agents**: change a guide only when its guidance is wrong ([#70](https://github.com/Lichess4545/arboters/pull/70)) ([bac8a50](https://github.com/Lichess4545/arboters/commit/bac8a50a166a43ac5f3094045923e8334ec4fc54))
- **agents**: keep arboters' code names out of the guides ([#73](https://github.com/Lichess4545/arboters/pull/73)) ([9e2d205](https://github.com/Lichess4545/arboters/commit/9e2d2055a5a9b951be2743021d90343484023f44))

## v0.7.0 — 2026-12-21

### Features

- **telemetry**: consistent log fields and a Grafana dashboard ([#63](https://github.com/Lichess4545/arboters/pull/63)) ([1b052fb](https://github.com/Lichess4545/arboters/commit/1b052fb59b3dc0d5a39d4f3388d770bf5cb6fe34))
- **scheduling**: schedule your own game with just a time, and reschedule with schedule ([#56](https://github.com/Lichess4545/arboters/pull/56)) ([59eee1e](https://github.com/Lichess4545/arboters/commit/59eee1e97179b2b3f59aa020ac1003f186e1d308))
- **subscriptions**: tell league subscribers whether each finished game counted ([#65](https://github.com/Lichess4545/arboters/pull/65)) ([a2f7fe0](https://github.com/Lichess4545/arboters/commit/a2f7fe08f8e2baa88d9f83950ca6f8f586a19ec0))
- **league_games**: accept a game link dropped in a league's games channel ([#57](https://github.com/Lichess4545/arboters/pull/57)) ([7ea4006](https://github.com/Lichess4545/arboters/commit/7ea400689f4c7e126263d4ae7a6d28cad0f71f00))
- **zulip**: confirm a proposed command with a thumbs-up reaction ([#32](https://github.com/Lichess4545/arboters/pull/32)) ([f1ad3c6](https://github.com/Lichess4545/arboters/commit/f1ad3c6c2659988e94c61acd9de7849f75608dba))

### Fixes

- **scheduling**: explain how channels are registered for scheduling ([#55](https://github.com/Lichess4545/arboters/pull/55)) ([1959b8c](https://github.com/Lichess4545/arboters/commit/1959b8c03bb36addb09aa95f14382fc2fe24d1ad))
- **game_monitor**: pace finished-game rechecks and fetch only new games ([#61](https://github.com/Lichess4545/arboters/pull/61)) ([4a8b98c](https://github.com/Lichess4545/arboters/commit/4a8b98c3d3b7e6308af84137cd667b739fd5f965))
- heltour retries ([#29](https://github.com/Lichess4545/arboters/pull/29)) ([28cb571](https://github.com/Lichess4545/arboters/commit/28cb57123057b86dc95adb1c16f94f681ab2e5d7))

### Documentation

- split agent instructions into focused guides ([#51](https://github.com/Lichess4545/arboters/pull/51)) ([3ce2dc1](https://github.com/Lichess4545/arboters/commit/3ce2dc1de2906b64bce9923bedde133641304635))
- **agents**: add a review rubric and a skill that applies it ([#53](https://github.com/Lichess4545/arboters/pull/53)) ([aa628f2](https://github.com/Lichess4545/arboters/commit/aa628f2dfa0518252936d2aa2fb3a9b8775d3b65))

### Tests

- **architecture**: enforce module, adapter, and style rules from the guides ([#60](https://github.com/Lichess4545/arboters/pull/60)) ([5f3b61b](https://github.com/Lichess4545/arboters/commit/5f3b61bc86117b2a9f8716b735600ab047814bd6))

### Tooling

- **deploy**: deploy production 0.6.1 ([9254531](https://github.com/Lichess4545/arboters/commit/925453144ff4dbcaa9dee80b625f7ffe23d18bdf))
- **deploy**: remove the unused Kubernetes manifests ([#62](https://github.com/Lichess4545/arboters/pull/62)) ([cf8e105](https://github.com/Lichess4545/arboters/commit/cf8e105a64b9273faf7e2f8df8cee03a7d499c3f))
- port the nixpkgs pin check to nushell ([#64](https://github.com/Lichess4545/arboters/pull/64)) ([7199349](https://github.com/Lichess4545/arboters/commit/71993497de631447c111d7f25a9426496b32d45f))
- check pull request titles, bodies, and commit messages against the guides ([#52](https://github.com/Lichess4545/arboters/pull/52)) ([eca6248](https://github.com/Lichess4545/arboters/commit/eca6248eb586afa28e78aa5a21da7617b0095396))
- **lints**: enforce guide rules with clippy disallowed lists ([#59](https://github.com/Lichess4545/arboters/pull/59)) ([950732f](https://github.com/Lichess4545/arboters/commit/950732fdf11b5ee5e6f83b62793036c727efc760))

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

