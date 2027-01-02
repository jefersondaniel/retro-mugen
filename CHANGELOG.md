# Changelog

## [0.2.0](https://github.com/jefersondaniel/retro-mugen/compare/v0.1.3...v0.2.0) (2027-01-02)


### ⚠ BREAKING CHANGES

* **online:** both players need this version. Older builds can't connect to it. The lobby needs no change.

### Features

* add an Advanced options page ([#38](https://github.com/jefersondaniel/retro-mugen/issues/38)) ([1109d20](https://github.com/jefersondaniel/retro-mugen/commit/1109d20105e9827224b7976c21b34f64537e55a8))
* **online:** connect players with the engine's link on every platform, the PlayStation Vita included ([#51](https://github.com/jefersondaniel/retro-mugen/issues/51)) ([6ccdc32](https://github.com/jefersondaniel/retro-mugen/commit/6ccdc329781f76d7aca63c2aca64a32d19ec0acb))
* play on a PlayStation Vita (experimental) ([#43](https://github.com/jefersondaniel/retro-mugen/issues/43)) ([d1f77f6](https://github.com/jefersondaniel/retro-mugen/commit/d1f77f6ab1baf5069071bbb9032f18131f862a9d))


### Bug Fixes

* keep overlapping command attempts on their own time limits ([#50](https://github.com/jefersondaniel/retro-mugen/issues/50)) ([a983b7f](https://github.com/jefersondaniel/retro-mugen/commit/a983b7f1577ddc16a8b5b29e293cf0ed04f0e2f4))
* keep reading state controllers after an unlabeled [State] section ([#48](https://github.com/jefersondaniel/retro-mugen/issues/48)) ([03f0692](https://github.com/jefersondaniel/retro-mugen/commit/03f069221274100ac7c51811da1b78d1350e1acd))
* run large games on devices with little memory ([#28](https://github.com/jefersondaniel/retro-mugen/issues/28)) ([49b9c0b](https://github.com/jefersondaniel/retro-mugen/commit/49b9c0b4ea1c8509ef5b28f78be774137d83157c)), refs [#6](https://github.com/jefersondaniel/retro-mugen/issues/6)


### Performance

* decode full-colour pictures in fewer passes ([#34](https://github.com/jefersondaniel/retro-mugen/issues/34)) ([588314e](https://github.com/jefersondaniel/retro-mugen/commit/588314ea752d727f441f416aa83429f9201d4061))
* **fonts:** decode a picture several letters share once ([#35](https://github.com/jefersondaniel/retro-mugen/issues/35)) ([d68f13b](https://github.com/jefersondaniel/retro-mugen/commit/d68f13be0d7c47897fc93523d9a7c050a8d75c72))
* hold only the part of a large portrait each screen shows ([#40](https://github.com/jefersondaniel/retro-mugen/issues/40)) ([184b986](https://github.com/jefersondaniel/retro-mugen/commit/184b98636cb7df0d38ceee5e7e3c0e2eb34a9fb4))
* make a fight's screen in parts while the versus screen shows ([#36](https://github.com/jefersondaniel/retro-mugen/issues/36)) ([ab4442a](https://github.com/jefersondaniel/retro-mugen/commit/ab4442a84940b84cb97f62be11f248a44c6c1337))
* make the Continue and win screens' letters only when they show ([#41](https://github.com/jefersondaniel/retro-mugen/issues/41)) ([d538bc7](https://github.com/jefersondaniel/retro-mugen/commit/d538bc7705412af639a25d97be4e104bab754ec6))
* run large games in less memory, and faster on slow devices ([#31](https://github.com/jefersondaniel/retro-mugen/issues/31)) ([1f951a2](https://github.com/jefersondaniel/retro-mugen/commit/1f951a2128911e9bb783a47b62b73b8214d0a273))

## [0.1.3](https://github.com/jefersondaniel/retro-mugen/compare/v0.1.2...v0.1.3) (2026-12-28)


### Documentation

* guide players by platform and move development to CONTRIBUTING ([#29](https://github.com/jefersondaniel/retro-mugen/issues/29)) ([d54a763](https://github.com/jefersondaniel/retro-mugen/commit/d54a76352a4846cd80710b13a5ba0ab063cf59ab))

## [0.1.2](https://github.com/jefersondaniel/retro-mugen/compare/v0.1.1...v0.1.2) (2026-12-27)


### Bug Fixes

* let a gamepad open the leave question in an online fight ([#25](https://github.com/jefersondaniel/retro-mugen/issues/25)) ([3c47034](https://github.com/jefersondaniel/retro-mugen/commit/3c470341ff3a262189ad6e5bea072d7691f47a48))
* start on systems that give the program a small stack ([#26](https://github.com/jefersondaniel/retro-mugen/issues/26)) ([034e1d4](https://github.com/jefersondaniel/retro-mugen/commit/034e1d4bf13e465b6cf3fff2d2dd37325ffcb093))

## [0.1.1](https://github.com/jefersondaniel/retro-mugen/compare/v0.1.0...v0.1.1) (2026-12-23)


### Bug Fixes

* start on Windows audio devices that refuse 44.1 kHz ([#24](https://github.com/jefersondaniel/retro-mugen/issues/24)) ([c0654ff](https://github.com/jefersondaniel/retro-mugen/commit/c0654ff0736b0bc1064a61adc4b8c21995f78983))


### Documentation

* give every crate a README with a tested example ([#20](https://github.com/jefersondaniel/retro-mugen/issues/20)) ([0d7e4e5](https://github.com/jefersondaniel/retro-mugen/commit/0d7e4e55bd1f32af2b4de74bba60990803cb8f55))

## 0.1.0 (2026-12-23)


### Features

* add retro-mugen, a M.U.G.E.N 1.1–compatible engine ([57fc5d6](https://github.com/jefersondaniel/retro-mugen/commit/57fc5d6d34b4ff3e9c4725fde8143b6cbe55e9cf))
* **docs:** add a documentation site with a playable browser demo ([#1](https://github.com/jefersondaniel/retro-mugen/issues/1)) ([dcfefbc](https://github.com/jefersondaniel/retro-mugen/commit/dcfefbcb4308f24d902486c1476ae7f2459eb7f7))
* publish ready-made downloads with every release ([#17](https://github.com/jefersondaniel/retro-mugen/issues/17)) ([5722039](https://github.com/jefersondaniel/retro-mugen/commit/572203944f038c0396628f94442a3248131efc0c))


### Bug Fixes

* **web:** raise the engine to 0.11.1 so sprite files load whole ([#2](https://github.com/jefersondaniel/retro-mugen/issues/2)) ([1681788](https://github.com/jefersondaniel/retro-mugen/commit/1681788301e566f675dc2735ceacb0fece436d40))


### Documentation

* a shorter README with the logo, and a page for RetroArch ([#15](https://github.com/jefersondaniel/retro-mugen/issues/15)) ([28b7854](https://github.com/jefersondaniel/retro-mugen/commit/28b7854be92746a78500f0de5a2f82db949516f2))
* guides, full reference, and controller and trigger pages generated from the code ([#5](https://github.com/jefersondaniel/retro-mugen/issues/5)) ([fa87c45](https://github.com/jefersondaniel/retro-mugen/commit/fa87c450442abbf15e8f8a5b1b117089c0a753fa)), refs [#3](https://github.com/jefersondaniel/retro-mugen/issues/3)
