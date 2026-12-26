# ADBHelper – AFK-Journey-Roadmap

Vergleich mit [ADB AutoPlayer, Stand 10. November 2026](https://github.com/AdbAutoPlayer/AdbAutoPlayer/tree/832fa24c8daa6aab62ca425fce1b9569b212eff2/src-tauri/src-python/adb_auto_player/games/afk_journey). Diese Liste nach jeder Umsetzung aktualisieren. Einen Punkt nach der lokalen Implementierung abhaken und ergänzen, wie er geprüft wurde. Veröffentlichungen separat vermerken.

## 1. Daily-Belohnungen

- [x] Freundesbelohnungen über Send & Receive
- [x] Postbelohnungen über Read All
- [x] Battle-Pass-Belohnungen (Noble Path)
- [x] Daily-Questbelohnungen einschließlich verfügbarer Meilensteine
- [x] Gildenquestbelohnungen

Alle fünf Schritte lassen sich einzeln im Daily-Editor hinzufügen. Im Emulator wurden Belohnungen für Noble Path, Daily Quests samt Meilensteinen und Gildenquests abgeholt. Für Send & Receive und Read All wurde die Erkennung der Bestätigung mit Emulator-Aufnahmen geprüft. In einem zweiten Emulatorlauf gingen alle fünf Schritte ohne verfügbare Belohnungen regulär weiter. Der Stand ist im lokalen Testbuild verfügbar.

Der Wechsel von Season Noble Path II zu Guild Quests nutzt den sichtbaren Zurück-Pfeil. Wenn das Spiel zur Weltansicht zurückkehrt, öffnet ADBHelper das Hauptmenü. Die Erkennung der Weltansicht wurde mit einer Aufnahme geprüft. Der Wechsel und beide aufeinanderfolgenden Daily-Schritte liefen im Emulator durch.

## 2. Arcane Labyrinth

- [ ] Einen vollständigen Lauf mit der vorhandenen Aufstellung abschließen.
- [ ] Wiederholungen bis zum eingestellten Ziel für Lucky-Flip-Schlüssel ergänzen.

## 3. Homestead

- [ ] Homestead Orders Helper: Minenressourcen abholen und lieferbare Aufträge abschließen.
- [ ] Fehlende Materialien herstellen. Stückzahl oder Ausdauer als Stopplimit anbieten.

## 4. Helden und Einkäufe

- [x] Collect Affinity
- [x] Level Up All Heroes
- [x] Equip New Equipment
- [x] Emporium für rabattierte Invite Letter, Affinitätsartikel und heldengebundene Temporal Essences
- [x] Single Pull in der Noble Tavern
- [x] Essence Swap

Alle sechs Aktionen sind optional im Daily-Editor verfügbar. Emporium prüft Produkt, Preis und Währung gegen getrennte Budgets pro Lauf. Die Budgets starten bei null. Single Pull verwendet einen vorhandenen Invite Letter. Essence Swap verwendet bestätigte Essenzkäufe aus demselben Lauf.

Die Invite-Letter-Einstellung ist als Diamantenbudget beschriftet. Die Daily-Kachel zeigt Preis und Budget, wenn das Angebot das Limit überschreitet. Mit einer Emulator-Aufnahme wurde geprüft, dass ein Angebot über 210 Diamanten bei 1 und 209 abgelehnt wird und bei 210 die Budgetprüfung besteht.

Die Kaufbestätigung liest den Diamantenstand im Guild Store aus einem engeren Ausschnitt. Aufnahmen des Kaufs bestätigten die Abbuchung von 210 Diamanten (157.976 → 157.766) und das Überspringen des ausverkauften Angebots.

Collect Affinity tippt pro Held zweimal in die Bildschirmmitte. Im Emulator stieg Sinbads Affinität mit ausgerüstetem Skin um zwei Punkte. Die Aktion erkennt auch Profile auf Maximalstufe wie Lily Mays Profil und vergleicht beim Wechsel den gerenderten Namenszug in zwei aufeinanderfolgenden Aufnahmen. Bei stark wechselndem Hintergrund kann der Titel des Helden den Vergleich zusätzlich bestätigen. Nach dem Schließen der Modellansicht bestätigen die Profilbedienelemente die Rückkehr, auch wenn die Animation den Namenszug verdeckt.

Im Emulator wurden die ersten 98 Helden und nach der ergänzten Titelerkennung die letzten 32 von Cryonaia bis Chippy geprüft. Mit der Rückkehrprüfung anhand der Bedienelemente lief der erneute Test über alle 47 Profile von Dunlingr bis Chippy. Aufnahmen von Lily May, Lyca, Baelran, Cryonaia, Sinbad und Dunlingr decken die gemeldeten Profilvarianten ab.

Equip New Equipment erkennt die Season-Equipment-Übersicht anhand der Klassensymbole und bestätigt Quick Equip auch über die Meldung „No equipment to replace“. Im Emulator wurden alle sechs Klassen geöffnet. Der abschließende Lauf bestätigte drei Ausrüstungswechsel und der Wiederholungslauf meldete keinen weiteren Wechsel.

Wenn die Vollbilderkennung die Klassenzeile überspringt, liest Equip New Equipment die Überschrift des Ausrüstungspanels separat. Beim erneuten Emulator-Test wurde der Ausrüstungswechsel für Warrior bestätigt. Der Wiederholungslauf endete ohne weitere Änderung.

Die Live-Vorschau bestätigte Helden und ihre exklusive Ausrüstung, alle drei Shopangebote sowie All-Hero Recruitment mit vorhandenem Invite Letter. Vollständige Live-Tests der übrigen Shopkäufe, Rekrutierung und des Essenztauschs stehen aus.

Level Up All Heroes liest die Resonanzstufe stärker vergrößert und verwendet bei Bedarf eine weitere Helligkeitsschwelle. Aufnahmen der Stufen 809, 842, 846 und 847 decken auch eine Ansicht ohne erkannte Überschrift der Heldenliste ab. Im Emulator wurde die Aufwertung von 847 auf 848 bestätigt und als eine Stufe gezählt.

## 5. Events und Hilfe

- [ ] Ravaged Realm
- [ ] Sunlit Showdown
- [ ] Frostfire Showdown
- [ ] Titan Reaver Proxy Battle
- [ ] Synergy & CC

Verfügbare Events zuerst umsetzen. Titan Reaver und Synergy & CC benötigen die Erkennung von Einladungen im Chat.

## 6. Minispiele und Quests

- [ ] Matching Cards
- [x] Fishing als Dashboard-Aktion. Findet Angelstellen auf der Karte der aktuellen Region, nutzt den automatischen Laufweg und sucht nach ausgeschöpften Versuchen erneut auf der Karte. Kartenerkennung, Ankunft und Start des Standard-Minispiels wurden im Emulator geprüft.
- [ ] Fishing: Fangbestätigung im durchgehenden Emulatorlauf prüfen.
- [ ] Auto-Progress Quests nach Matching Cards

## 7. Scanner

- [x] AFKJ Tracker Scan mit lokalem JSON-Export der Aufstiegs- und exklusiven Waffenstufen. Im ersten Emulatorlauf wurden 106 Aufstiegsstufen und 89 Waffenstufen erfasst. Der Scan kennzeichnete den Export als unvollständig, weil weitere Angaben offen waren.
- [x] Guild Manager Scan für Dream Realm, Supreme Arena, die aktive Season-AFK-Phase und Gildenaktivität. Im Emulator wurden zehn Dream-Realm-Einträge exportiert. Der jüngste Gildenlauf erfasste 64 Aktivitätsdatensätze bei 72 angezeigten Mitgliedern und kennzeichnete die JSON-Datei als unvollständig. Aufnahmen von Supreme Arena und Season AFK prüfen die Zeilenerkennung.
- [x] Optionaler Supabase-Abgleich von Gildenmitgliedern über `guild_states`. URL-Validierung und Namens- und ID-Abgleich sind getestet. Die Prüfung mit einem echten Guild-Manager-Zugang steht aus.

## Routinen und bestehende Aktionen

- [x] Eine gespeicherte Daily-Routine mit frei sortierbaren Schritten
- [x] Tabs für Belohnungen, Kämpfe, Helden und Shop im Daily-Editor. Alle 23 Schritte sind genau einem Tab zugeordnet. 140 automatisierte Tests bestanden.
- [x] Daily rechnet frühere Sanduhrenkäufe anhand der Preisstufe auf Tagesanzahl und Diamantenbudget an. Im Emulator wurde das Angebot für 300 Diamanten bei einem Limit von vier Käufen und 650 Diamanten bis zum Kauf geprüft. Bei erreichtem Limit lief der nächste Schritt an. Emporium überspringt den Schritt anhand der Kaufaufgabe im Spiel.
- [ ] Mehrere separat benennbare Routinen nach dem Vorbild der drei Custom Routines
- [x] AFK Stages und Season AFK Stages, Season Legend Trial, Union Campaign, Dura’s Trials, Arena und Supreme Arena
- [x] AFK Stages nutzt in der Weltansicht den sichtbaren Apex-Stage-Direkteinstieg. Im Emulator wurden aus der gemeldeten Weltansicht die Season-Aufstellung und danach die normale Aufstellung geöffnet.
- [x] Dura’s Trials wählt Battle oder Sweep anhand der sichtbaren Schaltfläche. Raid Treasure wurde anhand einer Battle-Aufnahme geprüft. Im Emulator wurden bei Arcane Treasure, Stufe 30, sechs Sweeps in einem Durchgang ausgeführt und der Verbrauch von sechs täglichen Versuchen bestätigt.
- [x] Dream Realm mit konfigurierbarer Kampfanzahl, standardmäßig maximal zwei pro Lauf
- [x] Dream Realm findet die Kachel in Battle Modes mit und ohne Guild-Duel-Banner. Beide Layouts wurden mit Aufnahmen geprüft. Im Emulator öffnete ADBHelper die Kachel mit Banner, bestätigte eine Ranglistenbelohnung und kehrte zur Dream-Realm-Übersicht zurück.
- [x] Dream Realm verlässt die Rangliste über den sichtbaren Zurück-Pfeil und erkennt automatisch abgeholte Belohnungen am verschwundenen Geschenksymbol. Im Emulator wurde die Rückkehr nach bereits erfolgter Abholung geprüft. Anschließend hat ein Daily-Test einen kostenlosen Kampf abgeschlossen. Geschenksymbol und Belohnungsfenster wurden anhand von Aufnahmen geprüft.
- [x] AFK-Belohnungen, kostenlose und Diamanten-Sanduhren, AFK-Stufenbelohnungen und Season-Phase-Ranglistenbelohnungen
- [x] Season-Phase-Ranglistenbelohnungen überspringen Phasen ohne First-Clear-Bereich. Im Emulator wurden District, Server und Guild in Phase 2 geprüft und Phase 1 wurde übersprungen.

## Fernsteuerung

- [x] Optionale Fernsteuerung vom Smartphone über ein Ende-zu-Ende-verschlüsseltes Relay (nur Windows, standardmäßig aus): Status, Log und letzte Daily ansehen, die acht freigegebenen Aktionen starten und stoppen. Lokal umgesetzt; der Ende-zu-Ende-Test (echter Worker gegen das PHP-Relay unter `php -S`, Telefonseite mit `crypto.js`) lief headless durch, einschließlich verworfener Altbefehle nach einem PC-Neustart. Handtests auf dem Smartphone, im Emulator und das Live-Relay stehen noch aus.

## Release-Stand

- 0.8.10: Neuer Held Grezhul mit Porträt, Kachel, Werten und Skills; Tephesia hat jetzt ebenfalls Kachel, Werte und Skills. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.10)
- 0.8.9: Fix: Homestead Requests übersah Aufträge mit Wish Points wie 18K/17K und brach bei „Ganze Ausdauer“ nach 15 Runden still ab; jetzt zählen nur Runden ohne Fortschritt. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.9)
- 0.8.8: Fix: Homestead Requests lieferte nur einmal – Ausdauer auf dunklem Nachthimmel, bei 4800 und in der Werkstatt jetzt lesbar; das neue „Process Cards aufwerten?“-Fenster wird abgelehnt und gemeldet. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.8)
- 0.8.7: Fix: Noble Tavern · Single Pull hing an der Frage, ob ein Held auf Höchststufe auf der Wunschliste bleiben soll („Continue“ steht jetzt links); die App tippt „Continue“ und meldet, dass die Wunschliste angepasst werden sollte. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.7)
- 0.8.6: Fix: Forge Equipment übersah herstellbare Teile, wenn ihre „Forge“-Schilder direkt nebeneinander lagen; die Schilder werden jetzt an ihrer grünen Farbe erkannt. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.6)
- 0.8.5: Fix: „Nur Tagesbelohnung“ hörte bei Homestead Requests zu früh auf (Balken 58/70 als 70 gelesen); das Tagesziel gilt jetzt erst beim grünen Haken nach der letzten Stufe, die Truhe wird nach jeder Lieferung abgeholt. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.5)
- 0.8.4: Neue Aktion Homestead Requests (Mine abholen, Aufträge nach Wish Points liefern, fehlendes Material in x10 herstellen und Zutaten umwandeln; fehlendes Rezept oder nicht angebautes Material wird gemeldet und übersprungen); Ziel „Nur Tagesbelohnung“ (Balken 70) oder „Ganze Ausdauer“ auf der Karte; Truhe am Requests-Balken wird abgeholt; Fertigkeits-Icons im Comp Builder; Routine-Listen scrollen während eines Laufs. 587 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.4)
- 0.8.3: Eigene Abläufe („My routines“, bis 10, nur Nicht-Kampf-Schritte) am PC und Handy starten; Einstellungen, Daily und eigene Abläufe übers Handy ändern (PC prüft gegen dieselben Grenzen); neue Aktion Forge Equipment (recyceln und alle Teile auf Höchststufe schmieden); Beta-Schild an AFKJ Tracker Scan und Guild Manager Scan; Copy link geht, Fenster startet in 16:10, Handy-Seite lädt nach Updates frische Dateien. 567 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.3)
- 0.8.2: AFK Stages öffnet die Stufe neu (höchstens zweimal), wenn sich das nächste vorgeschlagene Team nicht öffnen lässt, statt die Stufe nach wenigen Teams zu beenden. 508 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.2)
- 0.8.1: AFK Stages erkennt den einzelnen Knopf „Phantimal Challenge“, der nach Abschluss der normalen Stufen übrig bleibt; Season startet darüber, Normal gilt als erledigt statt mit Timeout abzubrechen. 507 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.1)
- 0.8.0: Fernsteuerung per Handy über ein Ende-zu-Ende-verschlüsseltes Relay auf dennis-guse.de (standardmäßig aus, Kopplung per QR-Code, ohne Konto); Noble Tavern liest den Briefzähler Ziffer für Ziffer, ein unklarer Schritt sperrt nur noch sich selbst; serde_json 1.0.157 (RUSTSEC-2026-0649/0650). 506 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.8.0)
- 0.7.5: Die Daily kauft die Diamant-Sanduhren wieder; sie bestätigt die Frage „Use 💎x50 to get 120 minutes worth of AFK Rewards?“ nur zum geplanten Preis. 431 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.7.5)
- 0.7.4: Die Update-Prüfung nutzt nicht mehr die begrenzte GitHub-API, daher erscheint „Update check failed: http status: 403“ nicht mehr (wirksam erst nach dem Update auf 0.7.4); begrenzt GitHub die Anfragen, zeigt ADBHelper eine klare Meldung. 431 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.7.4)
- 0.7.3: Die Daily bestätigt die wöchentliche Diamanten-Abfrage auch beim Kauf der Diamant-Sanduhren (nur zum geplanten Preis); Season Legend Trial, AFK Stages, Dura's Trials und Union Campaign enden sauber, wenn kein weiteres Team geöffnet werden kann; das Log nennt das Turm-Ende und zeigt die richtige Uhrzeit auch bei minimiertem Fenster. 425 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.7.3)
- 0.7.2: Comp Builder zeigt die Fertigkeiten der Bosse per Rechtsklick (gacha.gg, Yaphalla); die Daily läuft nach einem fehlgeschlagenen Schritt weiter, Collect Affinity weicht der 3D-Ansicht und der Liste aus, wartet nach dem Emulatorstart auf Android, erkennt Fabled Road im Battle Pass und bestätigt die wöchentliche Diamanten-Abfrage im Emporium. 421 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.7.2)
- 0.7.1: Fertigkeiten, Bosse und weitere Daten aus dem Bilderpaket erscheinen im Comp Builder sofort nach dem Entpacken, nicht erst nach einem Neustart. 398 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.7.1)
- 0.7.0: Comp Builder nach Yaphalla-Vorbild: Teams frei anlegen (bis 30) mit Name, Kommentar und Dream-Realm-Boss, Arena-Vorlagen, Artefakte, Feld-Werkzeuge, Customize Player, Duplikat-Prüfung, Fertigkeiten per Rechtsklick (gacha.gg), Doppelklick entfernt, Ascensions-Ansicht, Teilen-Bild eines oder aller Teams, Bibliothek gespeicherter Teams; alle Bilder kommen als signiertes Bilderpaket mit jedem Release; fehlende Porträts bei Neuinstallation behoben. 394 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.7.0)
- 0.6.0: Discord-Bild der Hero Box je Fraktion mit Symbol, Aufstiegs-Übersicht und Spielername, nach Aufstieg sortiert, 15 Spalten; Knöpfe deutlich sichtbar, Fenster in der Größe ziehbar; Natsus Porträt, lange Namen zweizeilig. 283 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.6.0)
- 0.5.7: Hero Box mit Porträts, Aufstieg und EX-Waffen-Stufe, Bild für Discord und Heldenerkennung über den Beinamen (nichts wird geraten); Heldendatenbank mit Werten und Fertigkeiten; Einstellungen bleiben nach Neustart; Battle-Pass-Quick-Claim auf Fabled Road. 278 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.5.7)
- 0.5.6: Records-Teams werden bis zum Listenende probiert, auch wenn zwei Spieler dieselbe Aufstellung nutzen (Union Campaign brach nach 3 Teams ab). 211 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.5.6)
- 0.5.5: Fishing angelt jede Stelle mit voller Bildrate, erkennt sofort auswerfende Stellen und liest den Ortspfeil robuster. 210 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.5.5)
- 0.5.4: Fishing startet auch im Homestead (tippt erst „World“). 209 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.5.4)
- 0.5.3 mit Fishing von Anfang bis Ende: Karten absuchen, zu jeder Stelle laufen, Biss in der Balkenmitte, Ende von selbst. 209 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.5.3)
- 0.5.2 findet auch ältere MuMu Player (Nemu), erklärt im Log ADB-Pfad, Ports und nicht bereite Geräte; Download nur noch als Installer. 175 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.5.2)
- 0.5.1 findet MuMu Player selbst (MuMu Player 12, andere Laufwerke, alle üblichen Ports). 170 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.5.1)
- 0.5.0 mit Installer (pro Benutzer, ohne Adminrechte) und Umstiegshilfe, signierten Updates (minisign), automatischen Wartezeiten, Log-Dateien, sicher gespeichertem Guild-Manager-Zugang, Fishing-Vorschau mit Warnhinweis und Sprachdateien. 166 automatisierte Tests bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.5.0)
- 0.4.8 behebt Fehler in Daily, Dura’s Trials und der Ausrüstungserkennung. 130 automatisierte Tests sind bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.4.8)
- 0.4.7 mit Daily-Tabs, Dream Realm sowie neuen Belohnungs-, Helden- und Shop-Aktionen. Windows-Build und 140 automatisierte Tests sind bestanden. [GitHub-Release](https://github.com/KaelanTesseract/ADBHelper/releases/tag/v0.4.7)
