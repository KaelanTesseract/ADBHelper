# Third-party notices

ADBHelper itself is distributed under the [MIT License](LICENSE). It contains
or builds on the following third-party material. Full license texts are in
[`licenses/`](licenses/).

## AFK Journey recognition templates

The images in [`assets/AFKJourney/`](assets/AFKJourney/) are small crops of the
AFK Journey game interface. ADBHelper compares them with device screenshots to
find buttons and screens.

| Source | Files | License |
| --- | --- | --- |
| [ADB AutoPlayer](https://github.com/AdbAutoPlayer/AdbAutoPlayer), copied unchanged | 496 of 529 | MIT, Copyright (c) 2024 AdbAutoPlayer (kept in [LICENSE](LICENSE)) |
| Cropped for ADBHelper from the game interface | 33 of 529 | Same terms as ADBHelper |

The ADBHelper crops are in `arena/`, `daily/`, `dream_realm/`, `duras_trials/`,
`fishing/` (map markers), `navigation/apex_stage_shortcut.png`, and
`progression/`.

AFK Journey and its interface artwork belong to the game's publisher.
ADBHelper is an independent tool and is not affiliated with or endorsed by the
publisher. The crops are used only to recognize the interface.

The framed pictures of the twelve seasonal and six pre-season artifacts in
[`assets/comp/game/artifacts/`](assets/comp/game/artifacts/) were supplied by
the ADBHelper maintainer; the game artwork belongs to its publisher. The Comp
Builder shows them in place of the artifacts' names.

## Application logo

`assets/adbhelper-logo-v2.png` was generated for ADBHelper with an image
generation tool; the prompt is in
[`assets/adbhelper-logo-v2-prompt.md`](assets/adbhelper-logo-v2-prompt.md).
It is part of ADBHelper and covered by its license.

## Interface fonts

The window uses egui's built-in fonts from the
[`epaint_default_fonts`](https://crates.io/crates/epaint_default_fonts) crate,
embedded in the executable.

| Font | Copyright | License |
| --- | --- | --- |
| Hack | Copyright (c) 2018 Source Foundry Authors; Bitstream Vera: Copyright (c) 2003 by Bitstream, Inc. | MIT and Bitstream Vera License, [`licenses/fonts-Hack.txt`](licenses/fonts-Hack.txt) |
| Ubuntu Light | Copyright 2011 Canonical Ltd. | Ubuntu Font Licence 1.0, [`licenses/fonts-Ubuntu-Font-Licence-1.0.txt`](licenses/fonts-Ubuntu-Font-Licence-1.0.txt) |
| Noto Emoji | Copyright 2013 Google Inc. | SIL Open Font License 1.1, [`licenses/fonts-OFL-1.1.txt`](licenses/fonts-OFL-1.1.txt) |
| emoji-icon-font, egui-icons (subset) | Copyright (c) 2014 John Slegers | MIT, [`licenses/fonts-emoji-icon-font-MIT.txt`](licenses/fonts-emoji-icon-font-MIT.txt), [`licenses/fonts-egui-icons.txt`](licenses/fonts-egui-icons.txt) |

## Root certificates

HTTPS connections (update check, optional Guild Manager roster) trust
Mozilla's root certificate list from the
[`webpki-roots`](https://crates.io/crates/webpki-roots) crate, under the
Community Data License Agreement - Permissive 2.0:
[`licenses/webpki-roots-CDLA-Permissive-2.0.txt`](licenses/webpki-roots-CDLA-Permissive-2.0.txt).

## Hero portraits and Comp Builder pictures

The installer brings the pictures in `assets` next to `ADBHelper.exe`; the same
files are published as the signed release file `ADBHelper-Assets.tar`, which
every in-app update (and a copy without the installer, once) unpacks to
`%APPDATA%\ADBHelper\assets`. The app never downloads pictures from their
sources; only the release build does.

- Artifact and unit pictures come from the official "AFK Journey UGC Asset
  Library", a Google Drive that the publisher Farlight provides for fan
  content.
- Hero portraits, the seven faction symbols and the six class symbols come from
  [arnecls/afjk-characters](https://github.com/arnecls/afjk-characters), which
  takes them from the [AFK Journey Fandom wiki](https://afk-journey.fandom.com/).

The pictures are artwork of AFK Journey; all rights belong to its publisher.
They are not part of this repository, carry no license, and are shown only
inside ADBHelper.

## Comp Builder data (Stargazer)

The arena maps, the 45-tile hex grid, the artifact lists and the phantimal
data in [`assets/comp/stargazer/`](assets/comp/stargazer/) are copied
unchanged from [Stargazer](https://github.com/tmdict/stargazer)
([afkstargazer.com](https://afkstargazer.com)), which publishes its code and
data under the MIT License (Copyright (c) 2025 Stargazer; full text in
[`licenses/stargazer-MIT.txt`](licenses/stargazer-MIT.txt)).
[`assets/comp/units.json`](assets/comp/units.json) adds a few summons and is
part of ADBHelper.

## Unit hex pictures (Yaphalla)

The finished hero and unit hex pictures of the Comp Builder, and the artifact
hexes in [`assets/comp/game/artifacts`](assets/comp/game/artifacts), come from
Yaphalla ([yaphalla.com](https://yaphalla.com)). The maintainer decided to use
them exactly as they are, as an explicit exception. The artwork belongs to the
game's publisher. The unit hexes are not stored in the repository: the list in
[`assets/comp/yaphalla-hexes.json`](assets/comp/yaphalla-hexes.json) names
them, only the release build downloads them (`scripts/Build-Assets.ps1`) and
ships them in `ADBHelper-Assets.tar` and the installer. The app itself never
downloads them.

The boss hex pictures of the Dream Realm bosses that gacha.gg does not list
(for example Glyphshade, Azkarion'Sol, Azora, Cinderwings, Crystal Crawler,
Gervan and Setsahara) also come from Yaphalla's boss list
([yaphalla.com/bosses](https://www.yaphalla.com/bosses)), under the same
explicit exception by the maintainer, used exactly as they are. Only the
release build reads the list and downloads the pictures
(`examples/fetch-bosses.rs`, run by `scripts/Build-Assets.ps1`) into
`comp/bosses/`, where they ship with `ADBHelper-Assets.tar` and the
installer; `data/bosses.json` marks these bosses with the source `yaphalla`.
The app never downloads them. A share picture with such a boss credits
Yaphalla in its footer.

The boss skills (names, cooldowns, descriptions and levels) of the bosses that
gacha.gg shows no skills for also come from Yaphalla's boss pages
(`yaphalla.com/bosses/<name>`; its full texts, with the numbers filled in),
likewise as an explicit exception by the maintainer. Only the release build
reads them (`examples/fetch-bosses.rs`) and ships them as part of
`data/bosses.json`; the app never downloads them. The boss skill window credits
"Skills: Yaphalla".

## Hero skills and bosses (gacha.gg)

The hero skills in the Comp Builder's skill window (names, cooldowns, unlocks,
descriptions, every skill level and the skill icons) and the base stats per
ascension come from
[gacha.gg](https://www.gacha.gg), used with written permission from gacha.gg
(no conditions, 2026-11-28). The game texts belong to the game's publisher.
The data is not stored in the repository: only the release build reads the
hero pages (`examples/fetch-hero-skills.rs`, run by
`scripts/Build-Assets.ps1`) and ships the result as `data/hero-skills.json`
and the skill icons in `comp/skills/` in `ADBHelper-Assets.tar` and the
installer. The icons belong to the game's publisher. The app itself never
downloads them.

The Dream Realm bosses of the Comp Builder (boss names, their groups and the
boss pictures) also come from gacha.gg, with the same written permission
(2026-11-28), including their pictures. The pictures belong to the game's
publisher. Only the release build reads the bosses page
(`examples/fetch-bosses.rs`, run by `scripts/Build-Assets.ps1`) and ships
`data/bosses.json` and the pictures in `comp/bosses/` in
`ADBHelper-Assets.tar` and the installer; the app never downloads them. A
share picture with a boss picture credits gacha.gg in its footer.

The current-season bosses' skills ("Skills on Hell": names, active or passive,
cooldowns and descriptions) come from the same bosses page, with the same
written permission, and ship as part of `data/bosses.json`. The boss skill
window credits "Skills: gacha.gg".

## Rust crates

All other code comes from Rust crates under the permissive licenses allowed in
[`deny.toml`](deny.toml) (mainly MIT and Apache-2.0). `cargo deny check`
enforces this before every release. List every crate and its license with:

```powershell
cargo deny list -l crate
```
