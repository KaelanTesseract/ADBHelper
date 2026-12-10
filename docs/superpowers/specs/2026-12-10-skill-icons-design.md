# Skill icons in the skill window – short design

## Why

The Comp Builder's skill window shows names and texts of a hero's skills but
no pictures. In the game and on gacha.gg every skill has an icon; the user
wants the same in ADBHelper, to recognise skills at a glance.

## What

- Each skill card in the skill window shows the skill's icon **left of the
  skill name** (decided by the user, 2026-12-10), in the header row with the
  slot badge.
- A skill without an icon looks as today.
- Hero skills only; boss skills stay without icons for now (later, same way).

## Approaches

- **Ship icons in the picture package (chosen).** The release build already
  reads every gacha.gg hero page (`examples/fetch-hero-skills.rs`); it also
  reads each skill's icon address, downloads every icon once to
  `comp/skills/`, and writes the package path into `data/hero-skills.json`.
  Same pattern and same written permission as the boss pictures. The app
  never downloads anything.
- Download icons in the app at runtime: rejected, the app must not fetch from
  gacha.gg itself.
- Bundle icons in the repository: rejected, game art does not belong in the
  public repo.

## Details

- `WebSkill` gets `icon: Option<String>`: the page address while parsing, the
  package path (`comp/skills/<name>.png`, WebP bytes like the bosses) after
  the download; `None` if the download failed.
- Icons are shared between heroes (`icon_skill_common_cleanse`), so each is
  downloaded once; the file name is the page name without the hash.
- Only `https://www.gacha.gg/` addresses are downloaded.
- `hero_db::Skill` gets `icon: Option<String>`, filled by `merge_web_skills`.
- The skill window loads each icon once as a texture (key `skill:<path>`),
  cut into a hexagon with a warm rim like on gacha.gg (the icons are grey and
  would look flat as squares), and
  draws it about 36 px tall left of the slot badge.
- Visible to users only after the next release (new picture package).
- THIRD_PARTY.md names the skill icons next to the boss pictures.
