# Fernsteuerung von ADBHelper

<!-- Abschnitt für die Datenschutzerklärung auf dennis-guse.de (Spec §11, Hoster-Satz aus §13).
     Den Hoster-Satz am Ende des dritten Absatzes streichen, falls die Protokollierung
     für die Domain im Hosting-Panel abgeschaltet werden kann. -->

ADBHelper ist ein kostenloses Programm. Wenn Sie in ADBHelper die Funktion „Fernsteuerung" einschalten, tauschen Ihr PC und Ihr Smartphone über einen Weiterleitungsdienst (Relay) auf dieser Website Nachrichten aus, damit Sie ADBHelper vom Smartphone aus starten, stoppen und beobachten können. Solange die Funktion ausgeschaltet ist, baut ADBHelper dafür keine Verbindung auf.

Die Nachrichten sind Ende-zu-Ende verschlüsselt. Der Schlüssel wird ausschließlich auf Ihrem PC erzeugt und gelangt über den QR-Code direkt auf Ihr Smartphone; er wird nie an diesen Server übertragen. Wir können den Inhalt der Nachrichten deshalb nicht lesen.

Das Relay speichert ausschließlich die verschlüsselten Nachrichten, eine aus dem Schlüssel abgeleitete und zusätzlich gehashte Postfachkennung sowie den Zeitpunkt des Eingangs. Jede Nachricht wird nach spätestens 5 Minuten nicht mehr ausgeliefert und bei der nächsten Anfrage an das Relay endgültig gelöscht. Das Relay speichert keine IP-Adressen und kennt keine Benutzerkonten. Das Relay und die Webseite der Fernsteuerung setzen keine Cookies; nur die Anmeldeseite der Verwaltung (für den Betreiber) setzt ein technisch notwendiges Sitzungs-Cookie. Außerdem zählt das Relay, wie viele Geräte es nutzen: Dafür wird eine weitere, täglich neu gesalzene Kennung nur wenige Minuten verwendet und spätestens bei der nächsten Anfrage an das Relay endgültig gelöscht. Die stündlichen Zahlen (ohne personenbezogene Daten) werden 14 Tage aufbewahrt und danach ebenfalls bei der nächsten Anfrage an das Relay gelöscht. Beim Aufruf dieser Website verarbeitet unser Hosting-Anbieter technisch bedingt Ihre IP-Adresse und speichert sie in Server-Logdateien; auf Inhalt und Dauer dieser Protokollierung haben wir nur eingeschränkten Einfluss. Die Postfachkennung und der Inhalt der Nachrichten werden nicht protokolliert.

Die Webseite der Fernsteuerung speichert den Schlüssel im lokalen Speicher Ihres Browsers (localStorage), damit Sie die Verbindung nicht bei jedem Aufruf neu herstellen müssen. Diese Speicherung ist für die von Ihnen ausdrücklich gewünschte Funktion unbedingt erforderlich (§ 25 Abs. 2 Nr. 2 TDDDG). Mit „Diesen PC vergessen" auf der Seite löschen Sie ihn.

Rechtsgrundlage der Verarbeitung ist Art. 6 Abs. 1 lit. f DSGVO; unser berechtigtes Interesse ist die Bereitstellung der von Ihnen eingeschalteten Funktion. Sie können die Fernsteuerung jederzeit in ADBHelper ausschalten; mit „Neuen Code erzeugen" werden alle gekoppelten Geräte getrennt.

Verantwortlich: Dennis Guse, Fischbeker Str. 2a, 23869 Elmenhorst.
