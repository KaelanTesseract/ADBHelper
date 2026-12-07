// Texts of the page itself (spec §9.1). Labels from the PC arrive already
// translated in the PC's language and are shown as they are.

const TEXTS = {
  en: {
    title: "ADBHelper remote",
    noCode:
      "No PC paired. Open the link or scan the QR code from ADBHelper (Settings → Remote control).",
    badCode: "This link is broken. Copy it again from ADBHelper.",
    noCrypto: "This browser cannot do the needed encryption. Open the page over HTTPS in a current browser.",
    connecting: "Connecting…",
    connected: "ADBHelper {ver} · updated {age} s ago",
    noAnswer:
      "No answer from ADBHelper for {secs} s – is it running with remote control on? Was a new code generated?",
    relayError: "Relay not reachable, retrying in {secs} s.",
    relayBusy: "Relay busy, retrying in {secs} s.",
    protoNewer: "Please reload the page.",
    protoOlder: "Please update ADBHelper.",
    emulator: "Emulator",
    emulatorConnected: "Connected: {name}",
    emulatorNone: "Not connected",
    running: "Running",
    idle: "Idle",
    dailyStep: "Daily step {step} of {steps}: {label}",
    actions: "Start",
    stop: "Stop",
    waitChallenge: "Buttons unlock when ADBHelper answers.",
    waitAck: "Sent, waiting for confirmation…",
    ackOk: "Confirmed.",
    noAck: "No confirmation",
    sendFailed: "Could not send. Please try again.",
    activity: "Activity",
    activityEmpty: "No mode started yet",
    lastDaily: "Last Daily result",
    refresh: "Refresh",
    noDaily: "No Daily result yet.",
    finished: "Finished: {when}",
    stoppedEarly: "Stopped before the end.",
    statsHead: "Mode · attempts · cleared · wins · losses",
    stepOk: "OK",
    stepFailed: "Failed",
    forget: "Forget this PC",
    forgotten: "This PC was removed from this browser. Scan the QR code again to pair.",
    device: "This phone: {dev}",
  },
  de: {
    title: "ADBHelper Fernsteuerung",
    noCode:
      "Kein PC gekoppelt. Öffne den Link oder scanne den QR-Code aus ADBHelper (Einstellungen → Fernsteuerung).",
    badCode: "Dieser Link ist beschädigt. Kopiere ihn erneut aus ADBHelper.",
    noCrypto:
      "Dieser Browser beherrscht die nötige Verschlüsselung nicht. Öffne die Seite über HTTPS in einem aktuellen Browser.",
    connecting: "Verbinde…",
    connected: "ADBHelper {ver} · vor {age} s aktualisiert",
    noAnswer:
      "Keine Antwort von ADBHelper seit {secs} s – läuft es mit eingeschalteter Fernsteuerung? Wurde ein neuer Code erzeugt?",
    relayError: "Relay nicht erreichbar, neuer Versuch in {secs} s.",
    relayBusy: "Relay ausgelastet, neuer Versuch in {secs} s.",
    protoNewer: "Bitte lade die Seite neu.",
    protoOlder: "Bitte aktualisiere ADBHelper.",
    emulator: "Emulator",
    emulatorConnected: "Verbunden: {name}",
    emulatorNone: "Nicht verbunden",
    running: "Läuft",
    idle: "Bereit",
    dailyStep: "Daily-Schritt {step} von {steps}: {label}",
    actions: "Starten",
    stop: "Stopp",
    waitChallenge: "Die Knöpfe werden frei, sobald ADBHelper antwortet.",
    waitAck: "Gesendet, warte auf Bestätigung…",
    ackOk: "Bestätigt.",
    noAck: "Keine Bestätigung",
    sendFailed: "Senden fehlgeschlagen. Bitte erneut versuchen.",
    activity: "Aktivität",
    activityEmpty: "Noch kein Modus gestartet",
    lastDaily: "Letztes Daily-Ergebnis",
    refresh: "Aktualisieren",
    noDaily: "Noch kein Daily-Ergebnis.",
    finished: "Beendet: {when}",
    stoppedEarly: "Vor dem Ende gestoppt.",
    statsHead: "Modus · Versuche · geschafft · Siege · Niederlagen",
    stepOk: "OK",
    stepFailed: "Fehler",
    forget: "Diesen PC vergessen",
    forgotten: "Dieser PC wurde aus diesem Browser entfernt. Scanne den QR-Code erneut zum Koppeln.",
    device: "Dieses Handy: {dev}",
  },
};

/** "de" for any German browser language, otherwise "en". */
export function pickLang(language) {
  return typeof language === "string" && language.toLowerCase().startsWith("de") ? "de" : "en";
}

/** Returns a translator for the language: t(id, vars) -> plain string. */
export function translator(lang) {
  const table = TEXTS[lang] || TEXTS.en;
  return (id, vars = {}) =>
    (table[id] ?? TEXTS.en[id] ?? id).replace(/\{(\w+)\}/g, (_, name) =>
      name in vars ? String(vars[name]) : `{${name}}`,
    );
}
