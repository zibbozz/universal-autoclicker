# Universal Autoclicker

Autoclicker und Makro-Werkzeug für Windows 10 und 11, geschrieben in Rust.
Die Oberfläche gibt es auf Deutsch und Englisch, in Dunkel und Hell.

## Download

Lade `universal-autoclicker.exe` aus dem
[neuesten Release](https://github.com/zibbozz/universal-autoclicker/releases/latest)
herunter und starte die Datei. Eine Installation ist nicht nötig.

Die Datei ist nicht signiert. Windows SmartScreen kann deshalb warnen
(„Weitere Informationen“ → „Trotzdem ausführen“). Die Prüfsumme liegt als
`universal-autoclicker.exe.sha256` beim Release:

```powershell
Get-FileHash .\universal-autoclicker.exe -Algorithm SHA256
```

## Funktionen

- **Klicker:** Maustasten oder eine Taste, einfach oder doppelt, Intervall mit
  Zufallsanteil, feste Positionen oder Mauszeiger, Vorlauf, Stopp nach Anzahl
  oder Dauer, mehrere Profile.
- **Kompakt oder Experte:** Der Klicker zeigt nur Eingabe, Intervall und Ort, und
  das Fenster passt sich an. **Expertenmodus** zeigt alle Optionen. Gesetzte, aber
  ausgeblendete Werte werden unten aufgelistet.
- **Positionen wählen:** abgedunkelter Bildschirm mit Fadenkreuz, Lupe und den
  vorhandenen Positionen. `Umschalt`+Klick nimmt mehrere nacheinander auf,
  Pfeiltasten verschieben den Zeiger um 1 px (mit `Umschalt` um 10 px).
- **Haltedauer:** Jeder Anschlag bleibt standardmäßig 40 ms gedrückt, bei kurzen
  Intervallen weniger. Verschluckt ein Spiel Anschläge, im Expertenmodus erhöhen.
- **Pause:** Läufe lassen sich anhalten und fortsetzen.
- **Start/Stopp oder Halten:** Der Klicker-Hotkey schaltet um, oder geklickt wird
  nur, solange die Taste gedrückt ist. Beim Halten entfällt der Vorlauf.
- **Makros:** Aktionsliste mit Mausklick, Mausbewegung, Scrollen, Taste, Text und
  Warten. Die laufende Aktion ist hervorgehoben. Wiederholungen und Tempo sind
  einstellbar.
- **Aufnahme:** Klicks mit Position, Tasten und Scrollen, auf Wunsch die ganze
  Mausbewegung.
- **Globale Hotkeys**, auch für jedes Makro.
- **Infobereich:** Beim Schließen läuft das Programm dort weiter (abschaltbar).
  Beim ersten Mal weist Windows darauf hin.
- **Immer im Vordergrund:** unter Einstellungen → Fenster.

## Hotkeys

| Taste | Wirkung |
|---|---|
| `F6` | Klicker starten und stoppen, oder klicken, solange gehalten |
| `F7` | Lauf pausieren und fortsetzen |
| `F9` | Aufnahme starten und beenden |
| `Strg`+`Alt`+`Esc` | Not-Stopp: beendet sofort alles |

Alle vier lassen sich in den Einstellungen ändern.

Im Fenster:

| Taste | Wirkung |
|---|---|
| `Strg`+`1` / `Strg`+`2` / `Strg`+`,` | Klicker / Makros / Einstellungen |
| `Strg`+`N` | Neues Makro |
| `Strg`+`R` | Aufnehmen |
| `Entf`, `Strg`+`D`, `Strg`+`Z` | Aktion löschen, duplizieren, rückgängig |
| `Alt`+`↑` / `Alt`+`↓` | Aktion verschieben |
| `Strg`+Klick, `Umschalt`+Klick | Mehrere Aktionen oder Positionen auswählen (Positionen nur im Expertenmodus) |
| `Umschalt`+`↑` / `↓`, `Strg`+`A` | Auswahl erweitern, alles auswählen |
| `Enter`, `Leertaste`, `F2` | Aktion bearbeiten, ein- oder ausschalten, Makro umbenennen |

## Gut zu wissen

- Fenster von Programmen mit Administratorrechten nehmen keine Eingaben an,
  solange der Autoclicker ohne diese Rechte läuft.
- Liegt der Mauszeiger über dem Fenster des Autoclickers, wartet der Klicker.
- Manche Spiele und Anti-Cheat-Systeme verbieten oder blockieren erzeugte
  Eingaben. Prüfe die Regeln, bevor du das Programm dort verwendest.
- Einstellungen, Profile und Makros liegen in
  `%APPDATA%\universal-autoclicker\config.json`.

## Selbst bauen

```powershell
cargo build --release
```

Die Datei liegt danach unter `target\release\universal-autoclicker.exe`.

Ein Release entsteht durch einen Tag `vX.Y.Z`, der zur Version in `Cargo.toml`
passt. GitHub Actions testet, baut und veröffentlicht die Datei.

## Fremde Bestandteile

IBM Plex (SIL Open Font License) und Phosphor Icons (MIT). Die Lizenztexte
liegen in `assets/licenses` und sind im Programm unter Einstellungen → Über
einsehbar.
