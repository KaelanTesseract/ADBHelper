# Gespeicherte Teams – Entwurf

Stand: 2026-11-29

## Warum

Der Maintainer möchte eigene Team-Aufstellungen sammeln, um sie später wieder zu verwenden. Gewählt: **einzelne Teams** speichern und mit einem Klick zurückladen.

## Betrachtete Ansätze

- **Einzelne Teams (gewählt):** Ein Team wird unter seinem Namen abgelegt und als neues Team geladen. Einfach, passt zu "eigene Aufstellungen sammeln".
- **Ganze Sätze (später):** Alle Teams eines Comps als Satz speichern und ersetzen. Mehr Aufwand (Ersetzen mit Rückfrage, Satznamen); kann auf der gleichen Datei aufbauen, wenn es gewünscht wird.

## Entscheidungen

### Modell (`src/comp/saved.rs`)

- Ein gespeichertes Team ist das vollständige `Team` (Name, Kommentar, Boss, Spielfeld, Einheiten, Artefakte; die Karte steht im Team als `map`) und `saved_at` (Unix-Sekunden).
- Datei `saved-teams.json` im Ordner von `comps.json`, mit `version` (1). Geschrieben über `settings::write` (temporäre Datei, dann umbenennen), also atomar.
- Beim Lesen werden die Teams wie bei `comps.json` repariert (unbekannte Karte, Helden, Namenslängen).
- Fehlt die Datei: leere Bibliothek. Ist sie kein gültiges JSON: sie wird wie bei `comps.json` zu `saved-teams.json.broken` verschoben, die Bibliothek startet leer und es gibt eine Meldung; nichts wird still überschrieben. Ist sie nicht lesbar oder neuer (`version` größer 1), bleibt sie unberührt und Speichern ist in dieser Sitzung aus.
- Gleicher Name (Groß-/Kleinschreibung egal, Leerzeichen am Rand egal) ersetzt den vorhandenen Eintrag.

### Speichern

- Knopf "Team speichern" im Kopf der mittleren Spalte, neben Name und Boss. Ohne Namen gilt der Standardname ("Team 3").
- Leeres Team (kein Held, kein Boss, keine Artefakte): Knopf aus, Tooltip erklärt es.
- Gibt es den Namen schon: Rückfrage "Überschreiben?" (Ja/Nein). Danach kurze Bestätigung in der Meldungszeile.

### Bibliothek

- Aufklappbarer Abschnitt "Gespeicherte Teams" in der linken Spalte, mit Suchfeld (Name, Kommentar, Bossname), neueste zuerst.
- Eintrag: Boss-Kopfbild, Name, Boss, Heldenzahl, Knöpfe "Laden" und "Löschen" (mit Rückfrage). Tooltip zeigt den Kommentar (ohne Kommentar die Karte).

### Laden

- Fügt das Team als **neues** Team hinzu und zeigt es; die Karte des Teams kommt mit, die Meldung nennt den Wechsel.
- Ist das gezeigte Team **völlig leer**, wird es ersetzt.
- Bei 30 Teams: Meldung "Höchstzahl erreicht", nichts passiert.
- Geändert: Ein Team mit nur einem Boss gilt jetzt **nicht** mehr als leer (`Team::is_empty`). Damit fragt auch "Team entfernen" bei einem Team mit nur Boss.
- Die Doppelte-Helden-Prüfung bleibt unverändert.
