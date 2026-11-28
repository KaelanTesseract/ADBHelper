# Comp Builder – Entwurf

Stand: 2026-11-28

## Warum

Dennis möchte in ADBHelper Teams ("Comps") für AFK Journey planen und als Bild in Discord teilen. Später wird der Comp Builder die Grundlage der Kampfsimulation. Vorbild ist der Editor von Yaphalla (yaphalla.com/editor). Dennis wünscht **alle Funktionen dieser Seite** und **mehrere Teams** (Variante B).

Comps zum Teilen sind allgemein gehalten: **ohne Aufstieg und EX-Stufe**. Aufstieg und EX gibt es nur in der eigenen Ansicht "Ascensions", wie bei Yaphalla.

## Ziele

- Ein neuer Reiter **"Comp Builder"** neben "Hero Box".
- 15 Teams (A1–A5, B1–B5, C1–C5), jedes mit eigenem Spielfeld, eigenen Helden und Artefakten.
- Alle Funktionen des Yaphalla-Editors (Liste unten).
- Bild eines Teams oder aller belegten Teams in die Zwischenablage und als PNG.
- Ein Datenmodell, das die Kampfsimulation später unverändert nutzen kann.

## Nicht-Ziele

- Die Kampfsimulation selbst, Zielpfeile, Wegfindung, Fertigkeitswirkungen.
- Links zum Teilen (URL), eine Bibliothek gespeicherter Comps, Honor Duel. Das alles hat Yaphalla nicht.
- Begleiter, die eine Fertigkeit erzeugt (z. B. Zwillinge getrennt), nur als frei setzbare Einheiten aus "Other".

## Anti-Ziele

- Keine Bilder oder Daten von Yaphalla, keine anderen Inhalte ohne Lizenz oder Freigabe.
- Keine Spielaufnahmen im Repository.
- Kein Rätselraten bei Namen: Einheiten kommen aus festen Listen.

## Ansätze

| Ansatz | Vorteil | Nachteil |
|---|---|---|
| **Eigener Reiter in egui (gewählt)** | passt zu ADBHelper, nutzt Heldendatenbank, Porträts und die Bildtechnik der Hero Box, keine neue Abhängigkeit | Wabenfeld, Drag & Drop und Bildausgabe selbst bauen |
| Eingebettete Webseite (WebView) | Web-Bibliotheken nutzbar | schwere neue Abhängigkeit, zweite Oberflächentechnik |
| Nur auf Yaphalla verlinken | kein Aufwand | kein eigener Comp Builder, keine Grundlage für die Simulation |

Dennis hat Variante B (mehrere Teams) und den vollen Funktionsumfang gewählt. Die Bauweise "eigener Reiter" ist meine Entscheidung, weil die anderen Wege weder zur App noch zur späteren Simulation passen.

## Quellen und Lizenz

| Inhalt | Quelle | Umgang |
|---|---|---|
| Arena-Karten (45-Waben-Feld, eigene/gegnerische/gesperrte/zerstörbare Felder), Saison-Artefakte, Vorsaison-Artefakte, Phantimals | github.com/tmdict/stargazer, `src/data/` | **MIT** (Code und Daten). Die benötigten JSON-Dateien werden ins Repo übernommen (`assets/comp/stargazer/`), Lizenz nach `licenses/stargazer-MIT.txt`, Eintrag in THIRD_PARTY.md mit Link zu afkstargazer.com |
| Helden, Fraktion, Klasse, Fakten | Heldendatenbank (`heroes.json`) | vorhanden |
| Heldenporträts, Fraktionssymbole, Klassensymbole | arnecls/afjk-characters | nicht im Repo; mit jedem Release ausgeliefert, siehe "Bilder verteilen" (Ausnahme von Dennis, gilt nun auch für die sechs Klassensymbole) |
| Artefakt-Bilder, Phantimal-Bilder | offizielle "AFK Journey UGC Asset Library" (Google Drive des Herausgebers Farlight, für Fan-Inhalte, nicht kommerziell) | nicht im Repo. Eine Liste der Drive-Datei-IDs (`assets/comp/ugc-files.json`) liegt im Repo; ausgeliefert mit jedem Release, siehe "Bilder verteilen" |

Zuordnung der Artefakt-Bilder: Die Dateien heißen `icon_sys_fairy_ep<Saison>_<n>.png`. Stargazer vergibt Saison-Artefakten die Nummer 6 + Platz im Saison-Set; `n` entspricht diesem Platz. Die Zuordnung steht fest in `ugc-files.json`.

**Risiko:** Das Drive enthält vermutlich nicht jede Saison. Fehlt ein Bild, zeigt der Builder eine Wabe mit dem Namen des Artefakts (bzw. der Einheit) in Schrift. Fehlende Bilder holen wir mit Dennis' Go aus dem Spiel (eigene Ausschnitte, privat, nicht im Repo).

## Bilder verteilen (Dennis, 2026-11-28)

Kein Nutzer lädt Bilder selbst von den Quellen. Das gilt für **alle** Bilder: Heldenporträts, Fraktions- und Klassensymbole, Artefakt- und Einheitenbilder. Die Quellen werden nur einmal je Release beim Bauen abgefragt.

- Der Release-Bau lädt alle Bilder (Porträts und Symbole aus afjk-characters, Comp-Bilder über `ugc-files.json`) und packt sie in **`ADBHelper-Assets.tar`**, ein eigenes Release-Asset neben EXE und Installer, mit SHA-256-Datei und einer Manifestdatei `assets.json` im Archiv (Version, Dateiliste mit SHA-256).
- `Sign-Release.ps1` signiert das Archiv wie EXE und Installer (`.minisig`).
- Der Installer bringt die Bilder weiterhin mit (aus demselben Ordner wie das Archiv).
- **Update in der App:** Beim Update lädt der Updater zusätzlich das Archiv des neuen Releases von GitHub, prüft SHA-256 (GitHub-`digest`) und Signatur wie bei der EXE und entpackt es nach `%APPDATA%\ADBHelper\assets\`. Gleiche Version wie installiert (Versionsvergleich) entfällt der Download.
- **Erster Start ohne Bilder** (z. B. einzelne EXE ohne Installer): Die App lädt das Archiv des eigenen, installierten Releases einmal von GitHub nach; der Knopf "Bilder laden" in der Hero Box tut dasselbe.
- Gesucht wird in dieser Reihenfolge: zuerst der Ordner mit der neueren `assets.json` (Installer-Ordner neben der EXE bzw. `%APPDATA%\ADBHelper\assets\`), dann bereits früher geladene Dateien im alten Ordner `heroes\portraits\web`.
- Die bisherigen Laufzeit-Downloads direkt von afjk-characters (Porträts, Fraktionssymbole) **entfallen**. Neue Helden oder Bilder kommen mit dem nächsten Release.
- Fehlt trotzdem ein Bild, zeigt die App die Ersatzdarstellung (Profilausschnitt bzw. Schrift-Wabe), ohne nachzuladen.

## Funktionen

Die Bezeichnungen der Oberfläche stehen in `locales/*.ftl` (Deutsch und Englisch); hier stehen die englischen.

### Kopfzeile

- Ansicht **Formations** / **Ascensions** (Ascensions erst wählbar, wenn ein Team Einheiten hat).
- **Check ALL Duplicates** (Schalter): Helden, die in mehr als einem Team stehen, bekommen einen roten Rand, in allen Teams.
- **Clear ALL Units**: entfernt alle Einheiten und Artefakte aus allen 15 Teams (mit Rückfrage).
- Reiter **Team A1 … C5**. Ein Team mit Einheiten ist im Reiter markiert.

### Linke Spalte

- Reiter **Artifacts**: Unterreiter **Seasonal** (aktuelle Saison) und **Pre-Season** (sechs feste). Klick setzt das Artefakt in den gewählten Artefakt-Platz, sonst in den ersten freien eigenen.
- Reiter **Tiles** (Malwerkzeug): **Hero** (normales Setzen), **Player**, **Enemy**, **Breakable**, **Unbreakable**, **Hero Swap**. Klick auf eine Wabe gibt ihr diesen Zustand; ein zweiter Klick mit demselben Werkzeug macht sie wieder leer. Steht eine Einheit auf einer Wabe, die nicht mehr Spieler- oder Gegnerfeld ist, wird sie entfernt.
- **Arena Presets**: Fenster mit Vorschaubildern aller Karten aus Stargazer (Arena I–V, Arena-Vorlagen AS1–AS4, Supreme Arena SR1–SR13) plus **Custom** (leeres 45er-Feld) und **Double Artifacts** (Arena I mit zwei Artefakt-Plätzen je Seite). Eine Karte zu wählen setzt die Felder des aktuellen Teams; Einheiten auf weiterhin passenden Feldern bleiben.
- **Customize Player**: Hintergrund (etwa 10 Farben/Muster) und Rahmenfarbe (etwa 10) der eigenen Waben, mit Vorschau. Gilt für alle Teams und das Bild, wird gespeichert.

### Spielfeld (Mitte)

- 45-Waben-Feld nach Stargazer (`grid.json`), Karte je Team, Standard: Arena I.
- Schalter **Grid** (leere Rasterwaben zeigen), **Enemy** (Gegnerseite zeigen), **Numbers** (Feldnummern), **Empty Artifacts** (leere Artefakt-Plätze zeigen), **Hide Logo** (ADBHelper-Logo im Bild ausblenden).
- Feldnummern wie im Spiel und bei Yaphalla: eigene Felder 1…n aufsteigend nach Waben-ID, gegnerische Felder ab 14 absteigend nach Waben-ID (bei Arena I genau Yaphallas 1–13 und 14–26).
- Artefakt-Plätze: je Seite einer (A1 eigen, A2 Gegner), bei "Double Artifacts" zwei.
- Einheit setzen: Einheit in der Liste anklicken, dann Wabe anklicken; oder Wabe zuerst, dann Einheit; oder ziehen und ablegen. Auf belegter Wabe wird ersetzt. Einheit von Wabe zu Wabe ziehen verschiebt bzw. tauscht.
- Höchstens 5 Helden je Seite (Spielregel); ein Held einmal je Team. Einheiten aus "Other" zählen nicht zu den 5 und dürfen mehrfach.
- **Hero Swap**-Felder: Einheit darauf zeigt ein Tausch-Symbol (wie im Spiel für Heldentausch-Felder).
- **Rechtsklick** auf eine Einheit (Liste oder Feld): Fenster mit ihren Fertigkeiten aus der Heldendatenbank (Namen, Abklingzeiten, Freischaltung, gelesene Texte, falls vorhanden). Auf dem Feld zusätzlich "Entfernen".
- **Invert Tiles**: tauscht eigene und gegnerische Seite (nur die Ansicht wird gedreht, Daten bleiben gleich, wie bei Stargazer).
- **Clear Units** (aktuelles Team, Felder bleiben), **Clear All** (aktuelles Team: Einheiten, Artefakte und Feldkarte zurück auf Arena I).

### Rechte Spalte (Einheiten)

- Reiter **Units** (alle Helden der Datenbank, auch nicht besessene) und **Other** (Phantimals der Saison aus Stargazer sowie Beschwörungen: Zanie Turret, Phraesto Clone, Elijah und Lailah einzeln).
- Filter nach Fraktion (Symbole) und Klasse (Symbole), Suche nach Name, Fraktion oder Klasse.
- Darstellung als Waben mit Porträt, sortiert nach Fraktion (Spielreihenfolge), dann Name. Schon gesetzte Helden des aktuellen Teams sind abgedunkelt.

### Ansicht "Ascensions"

- Je Team (alle belegten Teams untereinander) die Helden mit: Darstellung **Hex** oder **Card**, Aufstieg (Auswahl Elite … Paragon 4), EX-Stufe (+0 … +30).
- Startwerte: leer. Knopf **"Meine Werte übernehmen"** füllt Aufstieg und EX aus der Heldendatenbank (eigene Scans).
- Je Team **Copy** und **Save**: Bild der Heldenreihe mit Aufstieg und EX.

### Bild

- **Copy to Clipboard** und **Save to PNG** für das aktuelle Team; zusätzlich **"Alle Teams"**: alle belegten Teams nebeneinander (bis 5 je Zeile), mit Teamnamen.
- Inhalt: Spielfeld in den Farben aus "Customize Player", Porträts in Waben, Artefakte, optional Gegnerseite, Nummern und ADBHelper-Logo. Kein Aufstieg, keine EX-Stufe.
- Gespeichert wird nach `%APPDATA%\ADBHelper\comps\<Team>.png`; die App zeigt den Pfad und öffnet auf Wunsch den Ordner.
- Erzeugt mit derselben Technik wie das Hero-Box-Bild (`text_raster`, eigene Raster-Routinen), Wabenformen mit weichen Kanten.

### Speichern

- Alle 15 Teams, Ansichtsschalter und "Customize Player" werden automatisch in `%APPDATA%\ADBHelper\comps.json` gespeichert und beim Start geladen. Kaputte Datei: wird zu `comps.json.broken`, leerer Start (wie `heroes.json`).

## Datenmodell (für die spätere Simulation)

Eigenes Modul ohne Oberfläche, z. B. `src/comp/`:

- `Board`: 45 Waben, je Wabe ein Zustand (`Empty`, `Player`, `Enemy`, `Breakable`, `Unbreakable`, `HeroSwap`) und optional eine Einheit.
- `Unit`: Held (Heldendatenbank-ID) oder Sondereinheit (feste ID aus der "Other"-Liste).
- `Team`: Kartenname, `Board`, Artefakte je Seite (bis 2), Seitenansicht gedreht ja/nein.
- `Comp`: 15 Teams, Anzeigeoptionen, Spielerstil.
- Regeln (setzen, ersetzen, verschieben, tauschen, Höchstzahl, Doppelte) als reine Funktionen mit Tests.
- Wabenlage (Achsenkoordinaten aus `grid.json`) im Modell, damit Abstände und Reichweiten später berechnet werden können.

## Festlegungen nach der Prüfung (meine Entscheidungen)

1. **Hero Swap ist eine Markierung, kein eigener Zustand.** Eine Wabe ist `Empty`, `Player`, `Enemy`, `Breakable` oder `Unbreakable`; Spieler- und Gegnerwaben können zusätzlich "Hero Swap" tragen. Das Werkzeug "Hero Swap" schaltet die Markierung auf einer Spieler- oder Gegnerwabe um und tut auf anderen Waben nichts. Seite, Höchstzahl und Nummer bleiben die der Wabe.
2. **Aufstieg und EX werden gespeichert, je Team und Held.** Die Einheit im Modell trägt optional `ascension` und `ex_level`; sie stehen in `comps.json`. Das Teilen-Bild der Formation zeigt sie nie.
3. **Feldnummern auf jeder Karte:** eigene Waben 1…n aufsteigend nach Waben-ID, gegnerische Waben n+1… absteigend nach Waben-ID (Arena I: 1–13 und 14–26). Nur Spieler- und Gegnerwaben bekommen Nummern, Hero-Swap-Waben eingeschlossen.
4. **Bilder aus dem offiziellen Paket:** Die Liste `assets/comp/ugc-files.json` (Drive-Datei-ID → Artefakt bzw. Einheit) erstellt der Bauende selbst, indem er die Drive-Ordner durchsieht. Die Regel "6 + Platz" wird dabei an echten Stargazer-Dateien und den Bildern geprüft (Bild ansehen, Namen vergleichen); passt sie nicht, gilt die geprüfte Zuordnung. Umfang: Der Release-Bau lädt die Bilder (öffentliche Drive-Download-Adresse je Datei-ID, kein API-Schlüssel) und verteilt sie wie unter "Bilder verteilen"; ohne Bild greift die Schrift-Wabe. Das offizielle Paket enthält keine Season-8-Bilder (alle 12 saisonalen Artefakte, 5 Phantimals, phraesto-clone, elijah, lailah); sie zeigen den Namen. Die Regel "ID − 6" konnte nicht geprüft werden.
   Nachtrag 2026-11-28: Die zwölf Saison-Artefakte sind aus dem Spiel ausgeschnitten (Artefakt-Übersicht der Resonating Hall, rundes Wappen) und liegen mit Dennis' Zustimmung im Repository unter `assets/comp/game/artifacts/`; der Release-Bau packt sie mit ins Bilderpaket.
5. **"Check ALL Duplicates" prüft nur Helden.** Einheiten aus "Other" dürfen überall mehrfach stehen.
6. **Bild in Ascensions:** Teamname und die Reihe der Helden (Porträt bzw. Karte, Name, Aufstieg, EX), ohne Spielfeld. "Hex"/"Card" gilt für die ganze Ansicht und wird gespeichert.

## Was beim Bauen offen bleibt

- Genaue Farben, Abstände und Wabengröße der Oberfläche (Vorgaben: Design-Tokens der App, mindestens 1920×1080 gut nutzbar, Karten in einer Reihe gleich hoch).
- Aussehen der Darstellung "Card" in Ascensions (eigene Gestaltung, kein Spielrahmen).
- Welche ADBHelper-Logo-Variante im Bild steht.

## Prüfung

- Tests für Modell, Feldnummern, Karten-Laden, Regeln, Doppelte, Invert und Bildaufbau.
- Testbuild; Dennis prüft die Oberfläche bei 1920×1080.
- `cargo deny`, Clippy, alle Tests vor dem Commit; THIRD_PARTY.md und Lizenztexte ergänzt.
