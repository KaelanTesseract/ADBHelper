# Comp Builder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein Reiter "Comp Builder" mit allen Funktionen des Yaphalla-Editors (15 Teams, 45-Waben-Feld, Artefakte, Feld-Werkzeuge, Arena-Vorlagen, Ascensions, Bild), dazu die Auslieferung aller Bilder über eigene, signierte Release-Dateien.

**Architecture:** Ein oberflächenfreies Modell `src/comp/` (Karten, Feld, Regeln, Speichern) trägt den Builder und später die Simulation. `src/comp_image.rs` zeichnet die Bilder mit `text_raster` wie das Hero-Box-Bild. Die Oberfläche `src/app/comp_builder*.rs` folgt dem Muster der Hero Box. Bilder kommen aus `ADBHelper-Assets.tar` (Release-Asset, signiert), nie zur Laufzeit von den Quellen.

**Tech Stack:** Rust 1.99, egui/eframe 0.37, image 0.25, serde_json, minisign-verify, neu: `tar` (Entpacken).

**Spec:** `docs/superpowers/specs/2026-11-28-comp-builder-design.md`

## Global Constraints

- Neue Oberflächentexte nur über `tr!` mit Schlüsseln in `locales/en.ftl` und `locales/de.ftl`.
- `cargo fmt --all`, `cargo clippy --release --locked --all-targets -- -D warnings`, `cargo test --release --locked` und `cargo deny check` grün vor jedem Commit.
- Keine Spielaufnahmen und keine Bilder aus afjk-characters oder dem Drive im Repository; private Aufnahmen nur unter `.update-test/`.
- Stargazer-Daten (MIT) unverändert unter `assets/comp/stargazer/`, Lizenz in `licenses/stargazer-MIT.txt`, Eintrag in `THIRD_PARTY.md` mit Link zu https://afkstargazer.com.
- Oberfläche für 1920×1080 auslegen; Kacheln/Karten in einer Reihe gleich hoch; volle Breite nutzen.
- Bild zum Teilen zeigt nie Aufstieg oder EX-Stufe.
- Kein Nutzer lädt Bilder von afjk-characters oder Google Drive; nur der Release-Bau tut das.
- Arbeit auf Branch `feat/comp-builder`; Commits erst nach Dennis' OK, kein Push ohne Freigabe.

## Review Focus

- Eine Karte wechseln, während Einheiten auf jetzt gesperrten Feldern stehen: diese Einheiten verschwinden, die anderen bleiben, nichts stürzt ab. → Test in Task 3.
- Kaputte oder alte `comps.json` (fehlende Felder, unbekannte Helden-ID, unbekannte Karte): lädt mit Standardwerten, unbekannte Einheiten fallen weg. → Test in Task 4.
- Assets-Tar mit falscher Prüfsumme, falscher Signatur oder einem Pfad mit `..`: wird verworfen, vorhandene Bilder bleiben. → Test in Task 7.
- Held, der in der Datenbank fehlt oder kein Porträt hat: Wabe mit Namen statt Bild, im Builder und im Bild. → Test in Task 8.
- Sehr viele Teams im Bild "Alle Teams" (15 belegt): Bild bleibt in vernünftiger Größe (bis 5 Teams je Zeile). → Test in Task 8.

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `assets/comp/stargazer/**` | übernommene Stargazer-Daten (grid, arena, artifact, seasonal/artifact, seasonal/phantimal), unverändert |
| `assets/comp/units.json` | Sondereinheiten ohne Stargazer-Datei: Zanie Turret, Phraesto Clone, Elijah, Lailah (id, Name, Fraktion, Klasse) |
| `assets/comp/ugc-files.json` | Drive-Datei-ID → Bildname für Artefakte und Phantimals |
| `src/comp/mod.rs` | Modul-Wurzel, Re-Exports |
| `src/comp/data.rs` | Stargazer-Daten laden (per `include_str!`): Raster, Karten, Artefakte, Phantimals, Sondereinheiten |
| `src/comp/board.rs` | Feld: Wabenzustände, Hero-Swap-Markierung, Nummern, Karten anwenden, Malen |
| `src/comp/team.rs` | Einheiten, Team, Comp, Regeln, Doppelte |
| `src/comp/store.rs` | `comps.json` laden/speichern |
| `src/assets.rs` | Bilder finden (Installer-Ordner, `%APPDATA%\ADBHelper\assets`, alter Web-Ordner), Tar prüfen und entpacken |
| `src/comp_image.rs` | Bild eines Teams, aller Teams, Ascensions-Reihe |
| `src/app/comp_builder.rs` | Reiter, Zustand, Kopfzeile, Spalten |
| `src/app/comp_builder_board.rs` | Feld zeichnen und bedienen in egui |
| `src/app/comp_builder_ascensions.rs` | Ansicht Ascensions |
| `scripts/Build-Assets.ps1` | Bilder laden, `assets.json` schreiben, `ADBHelper-Assets.tar` packen |

---

### Task 1: Stargazer-Daten übernehmen und laden

**Files:**
- Create: `assets/comp/stargazer/…` (Kopie von `src/data/grid.json`, `src/data/arena/*.json`, `src/data/artifact/*.json`, `src/data/seasonal/artifact/*.json`, `src/data/seasonal/phantimal/*.json` aus tmdict/stargazer, Stand `main`), `assets/comp/units.json`, `licenses/stargazer-MIT.txt`, `src/comp/mod.rs`, `src/comp/data.rs`
- Modify: `src/main.rs` (`mod comp;`), `THIRD_PARTY.md`

**Interfaces:**
- Produces:
  - `pub struct HexPos { pub q: i32, pub r: i32 }` (Achsenkoordinaten; Zeilen und `qOffset` aus `grid.json`)
  - `pub fn grid() -> &'static [(u8, HexPos)]` — alle 45 Waben-IDs mit Lage
  - `pub struct MapPreset { pub key: String, pub label: String, pub ally: Vec<u8>, pub enemy: Vec<u8>, pub blocked: Vec<u8>, pub breakable: Vec<u8>, pub artifact_slots: u8 }`
  - `pub fn maps() -> &'static [MapPreset]` — Reihenfolge und Beschriftung: Arena I–V (`arena1`–`arena5`), Arena-Vorlage 1–4 (`preset-as1`–`as4`), Supreme Arena 1–13 (`preset-sr1`–`sr13`), dazu `custom` (alle leer) und `double-artifacts` (wie `arena1`, `artifact_slots: 2`)
  - `pub struct ArtifactInfo { pub key: String, pub name: String, pub seasonal: bool, pub season: u32, pub stargazer_id: u32 }`
  - `pub fn artifacts() -> &'static [ArtifactInfo]`
  - `pub struct SpecialUnit { pub key: String, pub name: String, pub faction: String, pub class: String }`
  - `pub fn special_units() -> &'static [SpecialUnit]` — Phantimals aus Stargazer plus `units.json`

- [ ] **Step 1: Tests schreiben** in `src/comp/data.rs`:
  - `the_grid_has_45_tiles_with_unique_positions`: `grid().len() == 45`, IDs 1..=45 je einmal, keine Lage doppelt.
  - `arena_one_matches_yaphallas_layout`: `maps()` enthält `arena1` mit 13 `ally` und 13 `enemy`, `ally` = `[1,2,3,4,5,6,7,8,9,10,12,13,16]`.
  - `every_map_uses_known_tiles`: alle IDs aller Karten in 1..=45, keine ID in zwei Listen derselben Karte.
  - `artifacts_cover_season_and_pre_season`: 12 Einträge mit `seasonal == true` (Bladestorm … Tidesurge), 6 mit `false` (Awakening, Blazing, Confining, Enlightening, Ironwall, Starshard).
  - `special_units_include_phantimals_and_summons`: enthält `gervan`, `seralyth`, `crystal-beetle`, `zanie-turret`, `phraesto-clone`.
- [ ] **Step 2:** `cargo test --release --locked comp::data` → FAIL (Modul fehlt).
- [ ] **Step 3:** Dateien kopieren (per `gh api repos/tmdict/stargazer/contents/<pfad>`), Lizenz kopieren, `data.rs` mit `include_str!` und `serde_json` in `OnceLock` umsetzen. Artefaktnamen aus dem Dateinamen, erster Buchstabe groß.
- [ ] **Step 4:** Tests grün, Clippy, `cargo deny check`.
- [ ] **Step 5:** THIRD_PARTY.md-Abschnitt "Comp Builder data (Stargazer)" ergänzen; Commit `feat(comp): Stargazer maps, artifacts and units`.

### Task 2: Feld (Board)

**Files:** Create `src/comp/board.rs`

**Interfaces:**
- Consumes: `grid()`, `MapPreset`
- Produces:
  - `pub enum TileKind { Empty, Player, Enemy, Breakable, Unbreakable }` (serde, `Default = Empty`)
  - `pub struct Tile { pub kind: TileKind, pub hero_swap: bool }`
  - `pub struct Board { tiles: [Tile; 45] }` mit `Board::from_map(&MapPreset) -> Board`, `fn tile(&self, id: u8) -> Tile`
  - `pub enum Brush { Player, Enemy, Breakable, Unbreakable, HeroSwap }`
  - `fn paint(&mut self, id: u8, brush: Brush)` — Spec-Regeln: gleicher Zustand nochmal → `Empty`; `HeroSwap` schaltet nur auf Player/Enemy die Markierung um
  - `fn numbers(&self) -> BTreeMap<u8, u32>` — eigene 1…n aufsteigend nach ID, Gegner n+1… absteigend nach ID
  - `fn side(&self, id: u8) -> Option<Side>` mit `pub enum Side { Player, Enemy }`

- [ ] **Step 1: Tests**:
  - `arena_one_is_numbered_like_yaphalla`: Feld 1→1, 16→13; Gegner: höchste Gegner-ID→14, niedrigste→26.
  - `painting_the_same_kind_twice_clears_the_tile`
  - `hero_swap_marks_only_player_and_enemy_tiles`: auf `Breakable` ohne Wirkung; Nummer und Seite bleiben mit Markierung gleich.
  - `custom_numbering_follows_painted_tiles`: 2 Spieler-, 3 Gegnerfelder gemalt → 1,2 und 3,4,5.
- [ ] **Step 2:** FAIL.  **Step 3:** umsetzen.  **Step 4:** grün.
- [ ] **Step 5:** Commit `feat(comp): board with tile kinds, hero swap and numbering`.

### Task 3: Team, Comp und Regeln

**Files:** Create `src/comp/team.rs`

**Interfaces:**
- Consumes: `Board`, `Side`, `maps()`
- Produces:
  - `pub enum UnitId { Hero(String), Special(String) }` (Heldendatenbank-ID bzw. Sondereinheit-Key; serde)
  - `pub struct Placed { pub unit: UnitId, pub ascension: Option<String>, pub ex_level: Option<u32> }`
  - `pub struct Team { pub map: String, pub board: Board, pub units: BTreeMap<u8, Placed>, pub artifacts: [Vec<Option<String>>; 2] /* [eigen, Gegner] */ }`
  - `pub const MAX_HEROES_PER_SIDE: usize = 5;`
  - `pub enum PlaceError { NotASideTile, SideFull, AlreadyInTeam }`
  - `impl Team`: `fn new() -> Team` (Karte `arena1`); `fn place(&mut self, tile: u8, unit: UnitId) -> Result<(), PlaceError>` (ersetzt Belegung); `fn move_unit(&mut self, from: u8, to: u8) -> Result<(), PlaceError>` (auf belegtes Feld = tauschen); `fn remove(&mut self, tile: u8)`; `fn set_map(&mut self, key: &str)` (behält Einheiten auf weiter passenden Feldern, Artefakt-Plätze auf `artifact_slots` gekürzt); `fn paint(&mut self, id: u8, brush: Brush)` (entfernt Einheit, wenn Feld keine Seite mehr hat); `fn set_artifact(&mut self, side: Side, slot: usize, key: Option<String>)`; `fn clear_units(&mut self)`; `fn clear_all(&mut self)`; `fn is_empty(&self) -> bool`
  - `pub struct Comp { pub teams: Vec<Team> /* 15 */, pub options: ViewOptions, pub style: PlayerStyle }`
  - `pub struct ViewOptions { pub grid: bool, pub enemy: bool, pub numbers: bool, pub empty_artifacts: bool, pub hide_logo: bool, pub inverted: bool, pub check_all_duplicates: bool, pub card_style: bool }`
  - `pub struct PlayerStyle { pub background: usize, pub outline: usize }`
  - `impl Comp`: `fn new() -> Comp`; `fn duplicates(&self) -> BTreeSet<String>` (Helden-IDs in mehr als einem Team; Sondereinheiten nie); `fn clear_all_units(&mut self)`
  - `pub const TEAM_NAMES: [&str; 15] = ["A1", …, "C5"];`

- [ ] **Step 1: Tests**:
  - `a_hero_stands_once_per_team`: zweites `place` desselben Helden → `AlreadyInTeam`.
  - `six_heroes_do_not_fit_one_side`: sechster → `SideFull`; Sondereinheit zählt nicht und darf doppelt.
  - `units_only_stand_on_side_tiles`: Feld `Breakable` → `NotASideTile`.
  - `moving_onto_a_unit_swaps_them`
  - `changing_the_map_keeps_units_on_matching_tiles` (Review Focus 1): Einheit auf Feld 1 und auf Feld 16, Wechsel auf `preset-as1` (16 nicht eigen) → nur Feld 1 bleibt.
  - `painting_away_a_side_removes_its_unit`
  - `duplicates_across_teams_count_heroes_only`
  - `double_artifacts_give_two_slots_per_side`
- [ ] **Step 2–4:** FAIL → umsetzen → grün.
- [ ] **Step 5:** Commit `feat(comp): teams, placement rules and duplicates`.

### Task 4: Speichern

**Files:** Create `src/comp/store.rs`

**Interfaces:**
- Produces: `pub fn load() -> (Comp, Option<String> /* Warnung */)`, `pub fn save(comp: &Comp) -> Result<(), String>`; Datei `comps.json` über `crate::settings::file/write`; kaputte Datei → `comps.json.broken` und leere Comp (wie `HeroDatabase::load_from`).

- [ ] **Step 1: Tests**: `a_comp_survives_a_save_and_load` (über `parse`/`to_bytes`), `old_or_partial_files_load_with_defaults` (fehlende Felder, unbekannte Karte → `arena1`, weniger als 15 Teams → aufgefüllt), `unknown_units_are_dropped` (Held-ID nicht in übergebener ID-Menge) (Review Focus 2).
- [ ] **Step 2–4:** FAIL → umsetzen (`#[serde(default)]` überall; `fn parse(bytes, known_heroes: &BTreeSet<String>) -> Result<Comp, String>`) → grün.
- [ ] **Step 5:** Commit `feat(comp): keep all teams in comps.json`.

### Task 5: Bild-Zuordnung aus dem offiziellen Paket

**Files:** Create `assets/comp/ugc-files.json`; Modify Spec-Notiz, falls die Regel abweicht

Format: `{ "artifacts": { "<key>": "<drive-file-id>" }, "units": { "<key>": "<drive-file-id>" } }`

- [ ] **Step 1:** Im Drive "AFK Journey UGC Assets" (https://drive.google.com/drive/folders/1rDfDEFJWSASMfCDAuBosoyocN7UZZPoe) unter `Graphic Assets/UI/Artifacts` je Saison-Ordner die Datei-IDs der Bilder `icon_sys_fairy_ep<S>_<n>.png` notieren (nicht die `_piece_`-Dateien); in `Graphic Assets/UI/Artifacts/Artifact Items` die Vorsaison-Artefakte; unter `Enemies`/`Heroes` die Phantimals und Sondereinheiten, soweit vorhanden.
- [ ] **Step 2:** Regel "Stargazer-ID − 6 = n" an mindestens drei Bildern prüfen (Bild ansehen, mit Artefaktwirkung/-namen vergleichen). Abweichung → geprüfte Zuordnung eintragen und in der Spec vermerken.
- [ ] **Step 3:** Fehlende Bilder (z. B. aktuelle Saison nicht im Drive) in einer Liste `missing` in derselben Datei vermerken; Dennis darauf hinweisen (Bilder aus dem Spiel nur mit Go).
- [ ] **Step 4:** Test in `src/comp/data.rs`: `ugc_files_name_only_known_artifacts_and_units` (jeder Key in `artifacts()`/`special_units()` vorhanden).
- [ ] **Step 5:** Commit `chore(comp): official asset file list`.

### Task 6: Bilder bauen, ausliefern, signieren

**Files:**
- Create: `scripts/Build-Assets.ps1`
- Modify: `scripts/Fetch-Portraits.ps1` (Ziel `target/assets/portraits`, plus Klassensymbole `target/assets/classes/<klasse>.png`), `scripts/Build-Release.ps1`, `installer/adbhelper.iss` (Quelle `..\target\assets\*` → `{app}\assets`), `.github/workflows/release.yml` (Asset-Liste um `dist/ADBHelper-Assets.tar` und `.sha256`), `scripts/Sign-Release.ps1` (`$files` um `ADBHelper-Assets.tar`), `THIRD_PARTY.md`, `RELEASING.md`

Layout im Tar und unter `{app}\assets`: `portraits/<key>.png`, `factions/<f>.png`, `classes/<c>.png`, `comp/artifacts/<key>.png`, `comp/units/<key>.png`, `assets.json` = `{ "version": "<x.y.z>", "files": { "<relativer Pfad>": "<sha256>" } }`.

- [ ] **Step 1:** `Build-Assets.ps1 -Destination target/assets` ruft Fetch-Portraits auf, lädt Comp-Bilder über `https://drive.google.com/uc?export=download&id=<id>`, prüft, dass jede Datei ein Bild ist, schreibt `assets.json`, packt mit `tar.exe -cf dist/ADBHelper-Assets.tar -C target/assets .` und schreibt die `.sha256`.
- [ ] **Step 2:** `Build-Release.ps1` ruft Build-Assets statt Fetch-Portraits; ISCC nimmt `target/assets`.
- [ ] **Step 3:** Lokal `scripts/Build-Release.ps1 -Version v<aktuell>` → `dist/ADBHelper-Assets.tar` existiert, `tar -tf` listet `assets.json` und `portraits/aliceth.png`.
- [ ] **Step 4:** Commit `build: ship all pictures as a signed ADBHelper-Assets.tar`.

### Task 7: Bilder finden und beim Update mitnehmen

**Files:**
- Create: `src/assets.rs`
- Modify: `Cargo.toml` (`tar = { version = "0.4", default-features = false }`), `src/main.rs`, `src/updater.rs`, `src/afk_journey/progression/hero_portraits.rs`, `src/afk_journey/progression/scanner/hero_db_scan.rs`, `src/app/hero_box.rs`, `locales/*.ftl`

**Interfaces:**
- Produces:
  - `pub fn find(relative: &str) -> Option<PathBuf>` — Reihenfolge: `{exe_dir}\assets`, `{exe_dir}\portraits` (alte Installer), `%APPDATA%\ADBHelper\assets`, `%APPDATA%\ADBHelper\heroes\portraits\web` (alte Downloads; `portraits/x.png` → `x.png`, `factions/x.png` → `factions/x.png`)
  - `pub fn installed_version() -> Option<String>` (aus `assets.json`)
  - `pub fn unpack_verified(tar: &Path, sha256: &str, signature: &str, version: &str) -> Result<usize, String>` — prüft SHA-256 und Signatur (bestehende `updater`-Routinen), entpackt nur relative Pfade ohne `..`/Laufwerk in einen Temp-Ordner, prüft jede Datei gegen `assets.json`, ersetzt dann `%APPDATA%\ADBHelper\assets` atomar (Rename); bei Fehler bleibt der alte Ordner
  - `updater::Release` bekommt `assets: Option<AssetBundle>` (`download`, `size`, `sha256`, `signature`); `parse_release` liest `ADBHelper-Assets.tar` (+`.minisig`) wie die EXE, optional
  - `pub fn updater::fetch_assets(release: &Release, progress) -> Result<usize, String>` und `pub fn updater::fetch_assets_of_running_version(progress)` (eigenes Release per Tag `v{VERSION}`)
- `hero_portraits`: `web_portrait`, `faction_icon` und neu `class_icon` suchen nur noch über `assets::find`; `fetch_missing`, `fetch_faction_icons`, Listing und Rohdownloads entfallen; der Scan ruft nichts mehr nach.
- `download_and_handoff`: vor dem EXE-Tausch `fetch_assets` aufrufen, wenn `assets` gesetzt und `installed_version() != Some(release.version)`; Fehler nur protokollieren, EXE-Update geht weiter.
- Hero Box "Porträts laden" ruft `fetch_assets_of_running_version`; beim Start einmalig, wenn `find("assets.json")` leer ist.

- [ ] **Step 1: Tests** in `src/assets.rs` (Review Focus 3): `a_tar_with_a_wrong_hash_is_refused`, `paths_leaving_the_folder_are_refused` (`../x.png`), `a_failed_unpack_keeps_the_old_pictures`, `pictures_are_found_in_the_old_download_folder_too`; in `updater.rs`: `the_assets_tar_is_read_when_present` und `a_release_without_assets_still_updates`.
- [ ] **Step 2–4:** FAIL → umsetzen → grün; `cargo deny check` mit `tar`.
- [ ] **Step 5:** Bestehende Porträt-Tests anpassen (Lookup statt Download); Commit `feat: pictures come only with ADBHelper releases`.

### Task 8: Bilder des Comp Builders

**Files:** Create `src/comp_image.rs`; Modify `src/main.rs`

**Interfaces:**
- Consumes: `Comp`, `Team`, `Board::numbers`, `grid()`, `assets::find`
- Produces:
  - `pub struct UnitPicture { pub name: String, pub portrait: Option<RgbaImage> }`
  - `pub struct Pictures<'a> { pub unit: &'a dyn Fn(&UnitId) -> UnitPicture, pub artifact: &'a dyn Fn(&str) -> Option<RgbaImage>, pub logo: Option<RgbaImage> }`
  - `pub fn team_picture(team: &Team, title: &str, options: &ViewOptions, style: &PlayerStyle, pictures: &Pictures) -> RgbaImage`
  - `pub fn all_teams_picture(comp: &Comp, pictures: &Pictures) -> Option<RgbaImage>` — belegte Teams, bis 5 je Zeile, Teamname darüber; `None`, wenn keins belegt
  - `pub fn ascension_picture(team: &Team, title: &str, card: bool, pictures: &Pictures) -> RgbaImage`
  - `pub const BACKGROUNDS: [Rgba<u8>; 10]`, `pub const OUTLINES: [Rgba<u8>; 10]` (Customize Player)
- Wabe: spitze Seite oben, Lage aus `HexPos`, weiche Kanten über Abstand zum Sechseck (wie `rounded_coverage` in `hero_box_image.rs`); Porträt in die Wabe beschnitten (oberer Bildteil, Gesicht); ohne Porträt Name in der Wabe.

- [ ] **Step 1: Tests**: `only_the_player_side_is_drawn_without_enemy` (Bildhöhe kleiner als mit `enemy: true`), `a_unit_without_portrait_shows_its_name` (Pixel in der Wabe ≠ Hintergrund, kein Absturz) (Review Focus 4), `the_share_picture_never_shows_ascension` (Team mit `ascension: Some("Paragon 4")` ergibt dasselbe Bild wie ohne), `all_teams_wrap_after_five` (15 belegte Teams → 3 Zeilen; Breite = 5 Teams) (Review Focus 5), `an_empty_comp_has_no_all_teams_picture`.
- [ ] **Step 2–4:** FAIL → umsetzen → grün. Ignorierter Test `sample_comp_picture` (schreibt Bild nach `ADBHELPER_SAMPLE_PICTURE`) zum Ansehen.
- [ ] **Step 5:** Commit `feat(comp): team, all-teams and ascension pictures`.

### Task 9: Reiter, Teams, Einheitenliste, Feld

**Files:**
- Create: `src/app/comp_builder.rs`, `src/app/comp_builder_board.rs`
- Modify: `src/app/mod.rs` (`Page::CompBuilder`, Reiter zwischen "Hero Box" und Einstellungen, Feld `comp_builder: CompBuilder`), `locales/*.ftl`

**Interfaces:**
- Produces: `pub(super) struct CompBuilder { comp: Comp, team: usize, selected_unit: Option<UnitId>, selected_tile: Option<u8>, brush: Option<Brush>, left_tab: LeftTab, unit_tab: UnitTab, faction: Option<String>, class: Option<String>, search: String, textures: HashMap<String, egui::TextureHandle>, message: Option<String>, view: View }`; `impl PlayerApp { fn show_comp_builder(&mut self, ui: &mut egui::Ui) }`; Speichern bei jeder Änderung über `store::save` (höchstens einmal je Frame).
- Kopfzeile: Formations/Ascensions (Ascensions nur wählbar, wenn ein Team Einheiten hat), "Check ALL Duplicates", "Clear ALL Units" (mit Rückfrage), 15 Team-Knöpfe (belegte markiert).
- Rechte Spalte: Units/Other, Fraktions- und Klassen-Symbolfilter (`assets::find("factions/…")`, `classes/…`), Suche (Name, Fraktion, Klasse; Groß/klein egal), Waben-Raster sortiert nach Fraktion (Spielreihenfolge) dann Name; gesetzte Helden des Teams abgedunkelt.
- Mitte: Feld mit Schaltern Grid, Enemy, Numbers, Empty Artifacts, Hide Logo; Setzen per Klick (Einheit→Feld, Feld→Einheit) und Ziehen (`egui` drag & drop payload `UnitId` bzw. Feld-ID); `PlaceError` als kurze Meldung (`tr!`); doppelte Helden mit rotem Rand, wenn "Check ALL Duplicates" an; Hero-Swap-Waben mit Tausch-Symbol (auch im Bild, Task 8); Rechtsklick → Fenster mit Fertigkeiten aus `heroes.json` und "Entfernen".
- Pure Hilfsfunktion mit Test: `fn unit_matches(search: &str, name: &str, faction: &str, class: &str) -> bool` — Test `search_finds_name_faction_and_class`.

- [ ] **Step 1:** Test `search_finds_name_faction_and_class` schreiben, FAIL.
- [ ] **Step 2:** Umsetzen; Testbuild starten; Dennis um Sichtprüfung bitten (Go vor jedem Handtest).
- [ ] **Step 3:** Commit `feat(comp): Comp Builder tab with teams, units and board`.

### Task 10: Linke Spalte, Vorlagen, Werkzeuge

**Files:** Modify `src/app/comp_builder.rs`, `src/app/comp_builder_board.rs`, `locales/*.ftl`

- Reiter Artifacts (Seasonal/Pre-Season; Klick setzt in gewählten Platz, sonst ersten freien eigenen) und Tiles (Hero, Player, Enemy, Breakable, Unbreakable, Hero Swap → `Brush`).
- "Arena Presets": Fenster mit Vorschaubildern aller `maps()` (kleines Feldbild aus `comp_image` oder direkt mit egui gemalt), Klick → `Team::set_map`.
- "Customize Player": 10 Hintergründe, 10 Rahmen aus `comp_image::BACKGROUNDS/OUTLINES`, Vorschau-Wabe, gespeichert in `PlayerStyle`.
- Unter dem Feld: Invert Tiles (`ViewOptions::inverted`, nur Ansicht), Clear Units, Clear All; Copy to Clipboard (`hero_box_image::copy_to_clipboard`), Save to PNG (`%APPDATA%\ADBHelper\comps\<Team>.png`, Pfad als Meldung, Knopf "Ordner öffnen"), "Alle Teams" (Bild aller belegten Teams).

- [ ] **Step 1:** Umsetzen; Testbuild; Sichtprüfung mit Dennis (Go).
- [ ] **Step 2:** Commit `feat(comp): artifacts, tile tools, presets, player style and pictures`.

### Task 11: Ansicht Ascensions

**Files:** Create `src/app/comp_builder_ascensions.rs`; Modify `src/app/comp_builder.rs`, `locales/*.ftl`

- Alle belegten Teams untereinander; je Held Aufstieg (Elite, Elite+, Legendary, Legendary+, Mythic, Mythic+, Supreme, Supreme+, Paragon 1–4) und EX (+0 … +30); Auswahl Hex/Card für die ganze Ansicht (`ViewOptions::card_style`).
- "Meine Werte übernehmen": aus `HeroDatabase::load_quietly()` je Held `progress.ascension`/`ex_weapon`.
- Je Team Copy und Save mit `comp_image::ascension_picture`.
- Pure Hilfsfunktion mit Test: `fn own_values(db: &HeroDatabase, unit: &UnitId) -> (Option<String>, Option<u32>)` — Test `own_values_come_from_the_hero_database`.

- [ ] **Step 1:** Test FAIL → umsetzen → grün; Sichtprüfung (Go).
- [ ] **Step 2:** Commit `feat(comp): ascensions view`.

### Task 12: Abschluss

**Files:** Modify `README.md` (Abschnitt "Comp Builder"), `THIRD_PARTY.md`, `releases/unreleased.md`

- [ ] **Step 1:** Volle Prüfung: fmt, Clippy, Tests, `cargo deny check`, lokaler Release-Bau mit `ADBHelper-Assets.tar`.
- [ ] **Step 2:** Vault-Notiz `D:\Vault\Vault\Projekte\ADBHelper\2026-11-28 Comp Builder.md` (geändert, warum, offen).
- [ ] **Step 3:** Commit `docs: Comp Builder`; Merge/Release erst nach Dennis' Freigabe.
