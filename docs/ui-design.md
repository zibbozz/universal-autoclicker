# UI-Design: Universal Autoclicker

Stand: 12.12.2026. Gilt für Version 0.1.0. Zielplattform Windows 11 und 10, Framework eframe/egui 0.38.

Dieses Dokument beschreibt die Oberfläche so, dass sie ohne Rückfragen gebaut werden kann. Es
beschreibt nur die UI. Wo die UI etwas vom vorhandenen Kern (`src/model.rs`, `src/engine.rs`,
`src/recorder.rs`, `src/win/hooks.rs`) braucht, das es dort noch nicht gibt, steht das in Abschnitt 16.

Inhalt

1. Design-Plan in Kurzform
2. Begriffe
3. Informationsarchitektur und Navigation
4. Fenster
5. Design-Tokens
6. Schriften und Icons
7. Komponenten
8. Ansichten und Wireframes
9. Zustände und Regeln
10. Aufnahme
11. Tray
12. Tastatur und Hotkeys
13. Animationen
14. Texte DE/EN
15. Hinweise zur Umsetzung in egui
16. Benötigte Erweiterungen am Kern
17. Priorisierung
18. Offene Punkte und Risiken

---

## 1. Design-Plan in Kurzform

```
Plattform/Stack: Windows-Desktop, eframe/egui 0.38, natives Fenster plus Tray-Icon
Nutzer/Job:      stellt einen Klicker ein oder nimmt ein Makro auf, startet per Hotkey,
                 schaut danach kaum noch ins Fenster. Wichtigste Frage: „Läuft es gerade?“
Farbe:           kühle Graphit-Neutraltöne, ein Signalgrün als Akzent (Start/Läuft),
                 Rot nur für Aufnahme und Fehler, Bernstein nur für Vorlauf und Warnung
                 Dark: bg #15181B · surface #1C2024 · text #E8EBED (14,9:1) · accent #5FD38D
                 Light: bg #F3F5F6 · surface #FFFFFF · text #171B1F (15,8:1) · accent #12733F
Typo:            IBM Plex Sans 12/13/16, IBM Plex Mono für alle Zahlen, Koordinaten, Tasten
Raster:          4 px, Abstände 4/8/12/16/24/32, Controls 28 px hoch, linksbündig
Layout:          Navigation, darunter ein durchgehender Statuskopf mit der einen Hauptaktion,
                 darunter die Ansicht, unten eine Zeile mit den Hotkeys
```

**Leitidee: Transportleiste.** Die App ist ein Abspiel- und Aufnahmegerät für Eingaben. Wie bei
einem Rekorder gibt es genau eine Stelle, die den Zustand zeigt und die Hauptaktion trägt: den
Statuskopf. Grün heißt Start und Läuft, Rot heißt Aufnahme, der Stopp-Knopf ist neutral. Alles
andere tritt zurück.

**Prinzipien**

1. Der Zustand ist immer lesbar. Statuskopf, Tray-Icon und Fenstertitel sagen dasselbe, jeweils mit
   Farbe, Symbol und Wort.
2. Eine Hauptaktion pro Ansicht. Sie sitzt im Statuskopf, immer an derselben Stelle, immer gleich groß.
3. Bewegung zeigt nur, was die Engine gerade tut (Takt, aktive Aktion, Vorlauf), oder woher ein
   Element kommt. Keine Bewegung zur Zierde, kein Hover-Effekt mit Animation.
4. Nichts geht verloren. Alles wird sofort gespeichert, Löschen lässt sich rückgängig machen,
   Bestätigungsdialoge gibt es keine.

**Geprüft gegen Defaults.** Bewusst nicht gewählt: Inter, Indigo, Radius 8 überall, Karten um jede
Gruppe, fast schwarzer Hintergrund mit Neonfarbe. Stattdessen: Gruppen entstehen durch Abstand und
eine Zwischenüberschrift, nicht durch Rahmen. Mono-Schrift nur dort, wo Ziffern nicht wackeln dürfen.
Die Makroliste hat einen eigenen Rhythmus: Aktionen sind 36 px hoch, Wartezeiten nur 24 px und
gedämpft, die Liste liest sich dadurch wie eine Taktfolge. Weggelassen wurden: Hotkey-Kürzel im
Startknopf (stehen in der Statuszeile), Rahmen um Formularabschnitte, animierte Hover-Zustände, alle
modalen Dialoge.

**Abweichungen von Plattformstandards, mit Grund**

| Abweichung | Grund |
|---|---|
| Eingebettete Schrift statt Segoe UI | egui zeichnet selbst, ohne ClearType. Mit eingebetteter Schrift sind Maße auf Windows 10 und 11 identisch, deutsche Texte brechen überall gleich. |
| Controls 28 px statt 32 px (Fluent) | Kleines Werkzeugfenster. Trefferflächen bleiben über 24 px. |
| Kein Mica, kein Blur | Mit egui nicht sinnvoll machbar. Ebenen entstehen durch Flächenstufen. |
| Tray-Menü zeigt Hotkeys und hat zwei Untermenüs | Hotkeys sind der Hauptweg der Bedienung, Makros und Profile sind Listen. |
| Schließen-Schaltfläche minimiert in den Infobereich | Die Hotkeys sollen aktiv bleiben. Abschaltbar, mit einmaligem Hinweis. |

---

## 2. Begriffe

Ein Begriff pro Ding, in der ganzen Oberfläche.

| Deutsch | Englisch | Bedeutung |
|---|---|---|
| Klicker | Clicker | der einfache Autoklicker mit Intervall |
| Profil | Profile | gespeicherte Klicker-Einstellung (`Profile`) |
| Makro | Macro | Liste von Aktionen mit Wiederholungen |
| Aktion | Action | ein Eintrag im Makro |
| Aufnahme | Recording | Mitschnitt von Eingaben als Aktionen |
| Hotkey | Hotkey | systemweite Tastenkombination, auch die eines Makros |
| Not-Stopp | Emergency stop | Hotkey, der alles sofort stoppt (`Hotkeys::stop`) |
| Vorlauf | Start delay | Wartezeit zwischen Start und erstem Klick (`start_delay_ms`) |
| Position wählen | Pick position | Position durch Klick am Bildschirm übernehmen |
| Mauszeiger | Pointer | aktuelle Mausposition |
| Infobereich | Notification area | Tray |

Anrede im Deutschen: du. Sentence case, keine Satzzeichen an Labels und Schaltflächen.

---

## 3. Informationsarchitektur und Navigation

```
Fenster
├── Navigation: Klicker | Makros | (Zahnrad) Einstellungen
├── Statuskopf: Zustand, Zähler, Hauptaktion            immer sichtbar
├── Ansicht
│   ├── Klicker
│   │   ├── Profil wählen und verwalten
│   │   ├── Aktion (Maus oder Tastatur)
│   │   ├── Intervall und Zufall
│   │   ├── Position (Mauszeiger oder feste Positionen)
│   │   └── Start und Ende (Vorlauf, Stoppen nach Anzahl oder Dauer)
│   ├── Makros
│   │   ├── Liste der Makros
│   │   └── Makro-Editor (öffnet sich an Stelle der Liste, mit Zurück)
│   │       ├── Name, Hotkey, Wiederholungen, Tempo
│   │       └── Aktionsliste, Parameter klappen in der Zeile auf
│   └── Einstellungen
│       ├── Globale Hotkeys
│       ├── Aufnahme
│       ├── Fenster
│       ├── Darstellung (Sprache, Design, Animationen)
│       └── Über (Version, Lizenzen, Datenordner)
└── Statuszeile: Hotkeys als Tastenkappen, Hotkey-Probleme
Tray-Icon mit Menü
```

Regeln

- Zwei Ebenen, nie mehr. Die einzige Verschachtelung ist Makros → Makro-Editor.
- Die Navigation bleibt in jedem Zustand bedienbar, auch während ein Lauf aktiv ist.
- **Ziel des Statuskopfs.** Der Statuskopf bezieht sich im Leerlauf auf ein Ziel: den Klicker oder
  ein Makro. Das Ziel wechselt auf „Klicker“, wenn die Ansicht Klicker geöffnet wird, und auf ein
  Makro, wenn es in der Liste ausgewählt oder im Editor geöffnet wird. In den Einstellungen bleibt
  das letzte Ziel stehen. Der Hotkey für den Klicker startet immer den Klicker, unabhängig vom Ziel.
- Es läuft immer nur eine Sache: Klicker, ein Makro, eine Aufnahme oder die Positionswahl.
- Einstellungen sind ein Zahnrad rechts in der Navigation, ohne Text. Das Symbol ist universell,
  der Tooltip nennt den Namen.

---

## 4. Fenster

| Eigenschaft | Wert |
|---|---|
| Standardgröße | 480 × 680 logische Pixel |
| Mindestgröße | 420 × 560 |
| Größe änderbar | ja, keine Maximalgröße |
| Titelleiste | nativ (Windows zeichnet sie), damit Snap-Layouts und Systemmenü funktionieren |
| Fenstertitel | „Universal Autoclicker“, in aktiven Zuständen „Läuft – Universal Autoclicker“, „Nimmt auf – …“, „Startet – …“ |
| Position und Größe | werden gespeichert (`persist_window`), beim Start auf einen sichtbaren Bildschirm geklemmt |
| Zweite Instanz | bringt das vorhandene Fenster nach vorn und beendet sich |
| Inhaltsbreite | Formulare wachsen nicht mit. Die Inhaltsspalte ist höchstens 720 px breit und linksbündig. Nur Listen (Positionen, Makros, Aktionen) nutzen die volle Spaltenbreite. |
| DPI | egui skaliert über `pixels_per_point`. Alle Maße in diesem Dokument sind logische Pixel. Zu prüfen bei 100, 125, 150 und 200 %. |
| Zoom | Strg+Plus, Strg+Minus, Strg+0 bleiben aktiv (egui-Standard), der Wert wird gespeichert |

Vertikale Aufteilung, von oben nach unten:

| Bereich | Höhe |
|---|---|
| Navigation | 36 |
| Statuskopf | 72 |
| Ansicht | Rest, scrollt vertikal |
| Statuszeile | 28 |

Breitenbudget bei Mindestbreite 420: Inhaltsrand 16 links und rechts, bleiben 388. Formularraster:
Labelspalte 112, Abstand 12, Feldspalte mindestens 264. Alle deutschen Texte in Abschnitt 14 sind
gegen diese Maße gerechnet (13 px Plex Sans, im Mittel 6,6 px je Zeichen).

---

## 5. Design-Tokens

Tokens werden zentral als Rust-Struktur `Theme` mit zwei Instanzen angelegt (`Theme::dark()`,
`Theme::light()`). Kein Widget enthält Farbwerte oder Maße als Zahl.

### 5.1 Farben

Kontraste sind mit der WCAG-2.2-Formel gerechnet, nicht geschätzt. Mindestwerte: Text 4,5:1,
Bedienelement-Grenzen und Symbole 3:1.

| Token | Dark | Light | Verwendung |
|---|---|---|---|
| `bg` | `#15181B` | `#F3F5F6` | Fensterhintergrund, Ansicht |
| `surface` | `#1C2024` | `#FFFFFF` | Navigation, Statuskopf im Leerlauf, Statuszeile |
| `surface_2` | `#252A2F` | `#E9EDEF` | Hover, Spur des Segmentschalters, Sekundärknopf (Dark) |
| `surface_3` | `#2F353B` | `#DDE2E6` | ausgewählte Zeile, gedrückt, Tastenkappe |
| `overlay` | `#2A3036` | `#FFFFFF` | Menü, Popover, Toast, Tooltip |
| `input_bg` | `#252A2F` | `#FFFFFF` | Eingabefelder, Dropdowns |
| `border` | `#343B42` | `#D5DBDF` | Trennlinien, Rahmen ohne Funktion |
| `border_strong` | `#6B7680` | `#7C8791` | Rahmen von Feldern, Checkbox, Schalter aus, Schieber im Segmentschalter |
| `text` | `#E8EBED` | `#171B1F` | Text |
| `text_muted` | `#A3ADB6` | `#55606A` | Sekundärtext, Labels, Wartezeilen |
| `text_disabled` | `#6C7781` | `#808B95` | deaktivierte Elemente |
| `accent` | `#5FD38D` | `#12733F` | Startknopf, Läuft, Auswahl, Fokusring |
| `accent_hover` | `#74DC9C` | `#0E6637` | Startknopf Hover |
| `accent_pressed` | `#4FBF7C` | `#0B5A30` | Startknopf gedrückt |
| `accent_fg` | `#06210F` | `#FFFFFF` | Text und Symbol auf `accent` |
| `accent_tint` | `#273D35` | `#DEEBE4` | Statuskopf „Läuft“, aktive Makrozeile |
| `red` | `#FF6F66` | `#B92B26` | Aufnahme, Fehler, Löschen im Menü |
| `red_fg` | `#2B0704` | `#FFFFFF` | Text auf `red` |
| `red_tint` | `#402D2F` | `#F5E1E1` | Statuskopf „Nimmt auf“, Fehlerhinweis |
| `amber` | `#F0B849` | `#8A5A00` | Vorlauf, Pausiert, Warnung |
| `amber_tint` | `#3E382A` | `#EFE8DB` | Statuskopf „Startet“, Warnhinweis |
| `inverse_bg` | `#E8EBED` | `#171B1F` | Stoppknopf |
| `inverse_fg` | `#15181B` | `#FFFFFF` | Text auf dem Stoppknopf |
| `scrim` | `#000000` 35 % | `#000000` 35 % | nur für das spätere Pick-Overlay |

Tönungen sind als feste Hex-Werte angegeben (Mischung aus `surface` und der Signalfarbe, Dark 16 %,
Light 14 %), damit keine Alpha-Überlagerung nötig ist.

**Geprüfte Kontraste**

| Paar | Dark | Light | Soll |
|---|---|---|---|
| `text` auf `bg` | 14,9 | 15,8 | 4,5 |
| `text` auf `surface` | 13,7 | 17,3 | 4,5 |
| `text` auf `surface_2` | 12,1 | 14,7 | 4,5 |
| `text` auf `surface_3` | 10,4 | 13,3 | 4,5 |
| `text` auf `overlay` | 11,1 | 17,3 | 4,5 |
| `text_muted` auf `bg` | 7,8 | 5,9 | 4,5 |
| `text_muted` auf `surface` | 7,2 | 6,4 | 4,5 |
| `text_muted` auf `surface_2` | 6,4 | 5,5 | 4,5 |
| `text_muted` auf `surface_3` | 5,4 | 4,9 | 4,5 |
| `text_muted` auf `accent_tint` | 5,1 | 5,2 | 4,5 |
| `text_muted` auf `red_tint` | 5,6 | 5,1 | 4,5 |
| `text_muted` auf `amber_tint` | 5,1 | 5,3 | 4,5 |
| `text` auf `accent_tint` | 9,7 | 14,1 | 4,5 |
| `accent` als Text auf `bg` | 9,5 | 5,4 | 4,5 |
| `accent` als Text auf `surface` | 8,7 | 5,9 | 4,5 |
| `accent` als Text auf `accent_tint` | 6,2 | 4,8 | 4,5 |
| `accent` auf `surface_3` (Markierung) | 6,6 | 4,5 | 3 |
| `accent_fg` auf `accent` | 9,1 | 5,9 | 4,5 |
| `accent_fg` auf `accent_hover` | 10,1 | 7,1 | 4,5 |
| `accent_fg` auf `accent_pressed` | 7,4 | 8,3 | 4,5 |
| `red` als Text auf `bg` | 6,6 | 5,6 | 4,5 |
| `red` als Text auf `surface` | 6,0 | 6,1 | 4,5 |
| `red` als Text auf `surface_2` | 5,3 | 5,2 | 4,5 |
| `red` als Text auf `red_tint` | 4,7 | 4,9 | 4,5 |
| `red` als Text auf `overlay` | 4,9 | 6,1 | 4,5 |
| `red_fg` auf `red` | 6,8 | 6,1 | 4,5 |
| `amber` als Text auf `bg` | 9,9 | 5,4 | 4,5 |
| `amber` als Text auf `surface` | 9,1 | 5,9 | 4,5 |
| `amber` als Text auf `amber_tint` | 6,5 | 4,9 | 4,5 |
| `inverse_fg` auf `inverse_bg` | 14,9 | 17,3 | 4,5 |
| `border_strong` auf `bg` | 3,8 | 3,4 | 3 |
| `border_strong` auf `surface` | 3,5 | 3,7 | 3 |
| `border_strong` auf `input_bg` | 3,1 | 3,7 | 3 |
| `border_strong` auf `surface_2` | 3,1 | 3,1 | 3 |
| `text_disabled` auf `surface` | 3,6 | 3,5 | ausgenommen, Ziel 3 |

`border` ist bewusst schwach (1,3 bis 1,6:1). Es trennt nur, es begrenzt nichts, das man treffen muss.

**Farbe ist nie der einzige Träger.** Jeder Zustand hat zusätzlich ein Symbol und ein Wort: Dreieck
und „Läuft“, Punkt und „Nimmt auf“, Zahl und „Startet in“. Fehler haben ein Warnsymbol und einen Satz.
Deaktivierte Aktionen erkennt man am leeren Kontrollkästchen, nicht nur am gedämpften Text.

### 5.2 Typografie

| Rolle | Schrift | Größe / Zeilenhöhe | Verwendung |
|---|---|---|---|
| `caption` | Plex Sans Regular | 12 / 16 | Hinweise, Metazeilen, Statuszeile, Fehlertext am Feld |
| `body` | Plex Sans Regular | 13 / 20 | Labels, Feldinhalte mit Text, Listenzeilen |
| `body_strong` | Plex Sans SemiBold | 13 / 20 | Schaltflächen, aktiver Tab, Zustandswort, Abschnittsüberschrift, Makroname in der Liste |
| `title` | Plex Sans SemiBold | 16 / 24 | Makroname im Editor, Titel „Einstellungen“, Titel leerer Zustände |
| `num` | Plex Mono Regular | 13 / 20 | Zahlen in Feldern, Koordinaten, Zeilennummern (dort 12), Zeiten |
| `keycap` | Plex Mono Regular | 12 / 16 | Tastenkappen |
| `num_lg` | Plex Mono Medium | 20 / 28 | Zähler und Koordinaten im Statuskopf |
| `countdown` | Plex Mono Medium | 40 / 48 | Vorlaufzahl |

Fünf Größen, zwei Gewichte je Familie. Keine Versalien, keine Kursive. Zahlen stehen in Feldern und
Listen rechtsbündig. Alle sich ändernden Zahlen (Zähler, Zeiten, Koordinaten) sind in Plex Mono
gesetzt, weil egui keine OpenType-Tabellenziffern schalten kann und die Werte sonst springen.

Zahlenformate: Deutsch `1.234` und `4,2 s`, Englisch `1,234` und `4.2 s`. Dauern unter 1 s als
`250 ms`, unter 60 s als `4,2 s`, darüber `02:05`, ab einer Stunde `1:02:05`. Laufzeit im Statuskopf
immer `00:02:05`. Zwischen Zahl und Einheit steht ein geschütztes Leerzeichen.

### 5.3 Abstände

Raster 4 px. Skala: 4, 8, 12, 16, 24, 32. Andere Werte gibt es nicht.

| Token | px | Verwendung |
|---|---|---|
| `space_1` | 4 | Symbol zu Text, Tastenkappe zu Beschriftung |
| `space_2` | 8 | Zeilenabstand im Formular, Schaltflächen nebeneinander, Überschrift zu erster Zeile |
| `space_3` | 12 | Label zu Feld, Innenabstand horizontal von Schaltflächen und Listenzeilen |
| `space_4` | 16 | Fensterrand links und rechts, Rand oben in der Ansicht |
| `space_5` | 24 | zwischen Formularabschnitten, Rand unten in der Ansicht |
| `space_6` | 32 | Abstände im leeren Zustand |

Abstand in einer Gruppe 8, zwischen Gruppen 24. Das Verhältnis 1:3 ersetzt Rahmen.

### 5.4 Radius, Rahmen, Schatten

| Token | Wert | Verwendung |
|---|---|---|
| `radius_s` | 4 | Tastenkappe, Kontrollkästchen, Tooltip, Fokus in Listenzeilen |
| `radius_m` | 6 | Schaltflächen, Felder, Segmentschalter, Hinweisbalken |
| `radius_l` | 8 | Menü, Popover, Toast, Positionsliste |
| `radius_full` | halbe Höhe | Schalter, Takt-Punkt |
| `stroke` | 1 px | alle Rahmen und Linien, wird nicht mit DPI skaliert |
| `focus_ring` | 2 px `accent`, 1 px Abstand nach außen | Tastaturfokus auf jedem Element |
| `shadow_1` | Versatz 0/4, Weichheit 16, Schwarz 40 % (Dark) bzw. 14 % (Light) | Menü, Popover, Toast |
| `shadow_2` | Versatz 0/8, Weichheit 24, Schwarz 50 % bzw. 18 % | gezogene Zeile |

Navigation, Statuskopf und Statuszeile sind durchgehende Bänder ohne Radius. Im Dark-Theme trägt die
hellere Fläche die Ebene, der Schatten ist dort kaum sichtbar und nur Ergänzung.

---

## 6. Schriften und Icons

| Datei | Zweck | Lizenz |
|---|---|---|
| `assets/fonts/IBMPlexSans-Regular.ttf` | Text | SIL Open Font License 1.1 |
| `assets/fonts/IBMPlexSans-SemiBold.ttf` | Betonung | SIL OFL 1.1 |
| `assets/fonts/IBMPlexMono-Regular.ttf` | Zahlen, Tastenkappen | SIL OFL 1.1 |
| `assets/fonts/IBMPlexMono-Medium.ttf` | große Zahlen | SIL OFL 1.1 |
| Phosphor Icons, Schnitt Regular, über das Crate `egui-phosphor` 0.15 (für egui 0.38) | Symbole | Icons MIT, Crate MIT oder Apache-2.0 |

Lizenzpflichten

- Die Plex-Dateien unverändert einbetten (`include_bytes!`). Nicht umbenennen, nicht selbst
  subsetten: „Plex“ ist ein reservierter Schriftname, veränderte Fassungen dürfen ihn nicht tragen.
- OFL-Text mit dem IBM-Urhebervermerk und die MIT-Lizenz von Phosphor liegen unter `assets/licenses/`
  und sind in der App unter Einstellungen → Über → „Lizenzen anzeigen“ lesbar.
- Segoe UI wird nicht eingebettet (nicht weiterverteilbar).
- Das Feature `subset` von `egui-phosphor` darf genutzt werden, um die Icon-Schrift auf die
  verwendeten Symbole zu kürzen.

Einbindung: Plex Sans Regular als erste Schrift von `FontFamily::Proportional`, Plex Mono Regular als
erste von `FontFamily::Monospace`, SemiBold und Mono Medium als benannte Familien
(`FontFamily::Name("semibold")`, `FontFamily::Name("mono_medium")`). Phosphor wird jeder Familie als
Ersatzschrift angehängt. Die Rollen aus 5.2 werden als `TextStyle::Name(..)` registriert.

Icons: ein Stil (Regular, Kontur), Größe 16 in Zeilen und Schaltflächen, 20 für das Zahnrad, 32 im
leeren Zustand. Farbe erbt die Textfarbe. Die vier Transportsymbole (Dreieck für Start, Quadrat für
Stopp, zwei Balken für Pause, gefüllter Kreis für Aufnahme) werden mit dem Painter gezeichnet, damit
sie in jeder Größe scharf und optisch mittig sitzen (Dreieck 1 px nach rechts versetzt).

| Zweck | Phosphor-Name |
|---|---|
| Einstellungen | `gear-six` |
| Zurück | `caret-left` |
| Dropdown | `caret-down` |
| Gruppe aufklappen | `caret-right`, gedreht `caret-down` |
| Mehr | `dots-three` |
| Ziehgriff | `dots-six-vertical` |
| Hinzufügen | `plus` |
| Duplizieren | `copy` |
| Löschen, Entfernen | `trash`, in Feldern `x` |
| Umbenennen | `pencil-simple` |
| Position wählen | `crosshair-simple` |
| Mausklick | `cursor-click` |
| Mausbewegung | `arrows-out-cardinal` |
| Scrollen | `mouse-scroll` |
| Taste | `keyboard` |
| Text eingeben | `text-t` |
| Warten | `timer` |
| Warnung | `warning` |
| Fehler | `warning-circle` |
| Erledigt | `check` |
| Rückgängig | `arrow-counter-clockwise` |
| Ordner | `folder-open` |

Die Namen sind gegen die Konstanten des Crates zu prüfen. Fehlt eines, das nächstliegende Symbol
desselben Schnitts nehmen.

App- und Tray-Icon: eigenes Zeichen, ein Mauszeiger mit zwei kurzen Bögen. Siehe Abschnitt 11.

---

## 7. Komponenten

Alle Maße in logischen Pixeln. „Trefferfläche“ ist die klickbare Fläche, sie darf größer sein als das
Sichtbare.

### 7.1 Schaltflächen

| Art | Höhe | Breite | Aussehen | Einsatz |
|---|---|---|---|---|
| Transport, Start | 40 | fest 132 | `accent`, Text `accent_fg`, `radius_m`, Symbol 14 links, `body_strong` | Starten, später Fortsetzen |
| Transport, Stopp | 40 | fest 132 | `inverse_bg`, Text `inverse_fg` | Stoppen, Beenden, Abbrechen im Vorlauf |
| Sekundär | 28 | Inhalt plus 12 Rand je Seite, mindestens 64 | Dark: `surface_2`, Light: `surface` mit Rahmen `border`. Hover `surface_3`. | Neues Makro, Aufnehmen, Position wählen |
| Symbolknopf | 28 × 28 | | nur Symbol 16, Hover `surface_2`, immer mit Tooltip | Mehr, Entfernen, Zahnrad (dort Symbol 20) |
| Textknopf | 20 | Inhalt | `body_strong` in `accent`, Hover unterstrichen | „Rückgängig“ im Toast, Aktion im Hinweisbalken |

Die Transport-Schaltfläche hat in allen Zuständen und Sprachen dieselbe Breite, damit der
Statuskopf beim Zustandswechsel nicht springt. Längster Text: „Fortsetzen“.

Zustände jeder Schaltfläche: normal, Hover (sofort, ohne Animation), gedrückt (eine Flächenstufe
dunkler bzw. `accent_pressed`), Fokus (Fokusring), deaktiviert (Text `text_disabled`, kein Hover).
Eine deaktivierte Schaltfläche hat immer einen sichtbaren Grund in ihrer Nähe, siehe 9.4.

### 7.2 Eingaben

| Komponente | Maße | Verhalten |
|---|---|---|
| Zahlenfeld | Höhe 28, Breite 72 (bis 6 Ziffern), Innenabstand 8, `num` rechtsbündig, Rahmen `border_strong`, Fläche `input_bg` | Tippen. Pfeil hoch und runter ändern um 1, mit Umschalt um 10. Mausrad ändert nichts. Beim Verlassen wird auf den erlaubten Bereich begrenzt. |
| Einheit | Dropdown 64 breit rechts neben dem Zahlenfeld, Abstand 4 | Wechsel rechnet den Wert um |
| Textfeld | Höhe 28, Innenabstand 8 | Eingabe übernimmt beim Verlassen oder mit Eingabe, Esc verwirft |
| Mehrzeiliges Textfeld | 3 Zeilen, Höhe 68, vertikal scrollend | für „Text eingeben“ |
| Dropdown | Höhe 28, Breite füllt die Feldspalte bis höchstens 240, `caret-down` 12 rechts | Liste auf `overlay`, Zeile 28, gewählter Eintrag mit `check` links und `body_strong` |
| Segmentschalter | Höhe 28, Spur `surface_2`, `radius_m`. Segment: Innenabstand 12, Text `text_muted`. Gewähltes Segment: Schieber `surface_3` (Light `surface`) mit 1 px `border_strong`, Text `text` in `body_strong`. | 2 bis 3 Optionen. Ein Tab-Stopp, Pfeil links und rechts wechseln. |
| Schalter | 36 × 20, Daumen 14. Aus: Spur transparent, Rahmen und Daumen `border_strong`. An: Spur `accent`, Daumen `accent_fg`. Trefferfläche ganze Zeile. | wirkt sofort |
| Kontrollkästchen | Kasten 16, `radius_s`, Trefferfläche 24 × 24. An: `accent` mit Haken in `accent_fg`. | |
| Tastenkappe | Höhe 20, Innenabstand 6, `radius_s`, Fläche `surface_3`, Rahmen `border`, Schrift `keycap` | nur Anzeige. Kombinationen als eine Kappe: `Strg+Alt+Esc`. |
| Tastenfeld | Höhe 28, Breite 168 bis 240, zeigt Tastenkappe oder Platzhalter, rechts Symbolknopf `x` zum Leeren | siehe 9.6 |

Feld-Zustände: normal, Hover (Rahmen `text_muted`), Fokus (Fokusring), Fehler (Rahmen `red`, darunter
Symbol `warning-circle` 16 und Satz in `caption`, Farbe `red`), Warnung (Rahmen bleibt, darunter
Symbol `warning` und Satz in `amber`), deaktiviert (Text `text_disabled`, Rahmen `border`).

Formularzeile: Label in `body`, Farbe `text_muted`, linksbündig in der 112 px breiten Labelspalte,
vertikal mittig zum 28 px hohen Feld. Abstand zwischen Zeilen 8. Abschnittsüberschrift in
`body_strong`, Farbe `text`, 8 darunter, 24 darüber.

### 7.3 Navigation

Höhe 36, Fläche `surface`, unten 1 px `border`. Tabs links, Beginn bei x = 4, Innenabstand je Tab 12,
so dass der Text des ersten Tabs bei x = 16 steht. Inaktiver Tab: `body`, `text_muted`. Aktiver Tab:
`body_strong`, `text`, darunter ein 2 px hoher Strich in `accent` über die Textbreite, der beim Wechsel
gleitet. Zahnrad als Symbolknopf rechts, 8 vom Rand. Ist die Ansicht Einstellungen offen, sitzt der
Strich unter dem Zahnrad.

### 7.4 Statuskopf

Durchgehendes Band, Höhe 72, Innenabstand 12 oben und unten, 16 links und rechts. Unten 1 px `border`.

```text
├──────────────────────────────────────────────────────────┤
│  (*) Zustandswort   Laufzeit             ┌────────────┐  │
│  Zähler oder Zusammenfassung             │  Transport │  │
│                                          └────────────┘  │
│==========================================================│
├──────────────────────────────────────────────────────────┤
```

| Teil | Maß und Stil |
|---|---|
| Takt-Punkt | Durchmesser 10, vertikal mittig zu Zeile 1 |
| Zeile 1 | Höhe 16. Zustandswort in `body_strong`, 8 Abstand, Laufzeit in `num` 12, `text_muted` |
| Zeile 2 | Höhe 28, 4 unter Zeile 1. Zähler in `num_lg` plus Einheit in `caption`, oder Zusammenfassung in `body`, `text_muted`, einzeilig |
| Transport-Schaltfläche | 132 × 40, rechtsbündig, vertikal mittig |
| Fortschrittslinie | Höhe 2, am unteren Rand, volle Breite |

- Zeile 1 und Zeile 2 ergeben mit dem Abstand 48, dazu 12 Innenabstand oben und unten.
- Der Takt-Punkt steht links von Zeile 1, Abstand 8 zum Zustandswort. Im Leerlauf ein leerer Ring
  (1,5 px, `text_muted`), sonst gefüllt in der Zustandsfarbe.
- Rechts die Transport-Schaltfläche, vertikal mittig. Ein Nebenknopf (Symbolknopf 40 × 40, Rahmen
  `border`) erscheint nur für Pause (später), 8 links daneben.
- Am unteren Rand liegt bei Läufen mit Grenze eine 2 px hohe Fortschrittslinie über die ganze Breite:
  Spur `border`, Füllung in der Zustandsfarbe.
- Die Zusammenfassung in Zeile 2 wird bei Platzmangel mit Auslassungspunkten gekürzt. Sie wiederholt
  nur, was im Formular darunter steht.
- Zähler in Zeile 2 werden nie gekürzt. Reicht die Breite nicht (links bleiben bei Mindestbreite
  244 px), entfällt zuerst der Zusatz „von 5.000“ bzw. „noch 00:42“, denn die Fortschrittslinie
  zeigt dasselbe. Beim Makro wechseln beide Angaben auf die Kurzform „Aktion 7/12“ und
  „Durchlauf 2/5“.

Inhalt je Zustand: Abschnitt 9.2.

### 7.5 Statuszeile

Höhe 28, Fläche `surface`, oben 1 px `border`, Innenabstand 16. Inhalt in `caption`: Paare aus
Tastenkappe und Beschriftung, 4 Abstand im Paar, 16 zwischen Paaren. Reicht die Breite nicht, fallen
Paare von rechts weg, in dieser Reihenfolge zuerst: Aufnahme, dann Start/Stopp. Der Not-Stopp bleibt
immer stehen.

| Zustand | Inhalt |
|---|---|
| Leerlauf | `[F6]` Start/Stopp, `[F9]` Aufnahme, `[Strg+Alt+Esc]` Not-Stopp |
| Vorlauf, Läuft | `[F6]` Stoppen, `[Strg+Alt+Esc]` Not-Stopp |
| Makro läuft | `[Hotkey des Makros]` Stoppen (entfällt, wenn das Makro keinen Hotkey hat), `[Strg+Alt+Esc]` Not-Stopp |
| Nimmt auf | `[F9]` Beenden, `[Strg+Alt+Esc]` Not-Stopp |
| Position wählen | `[Esc]` Abbrechen, `[Umschalt]` + Klick weitere Position |
| Hotkey-Problem | Symbol `warning` in `amber` und „1 Hotkey nicht aktiv“ als Textknopf, öffnet Einstellungen. Steht links vor den Paaren. |

### 7.6 Listenzeilen

**Aktionszeile im Makro-Editor.** Höhe 36, Wartezeile 24. Spalten von links:

| Spalte | Breite | Inhalt |
|---|---|---|
| Markierung | 3 | Strich in `accent`, nur bei der gerade laufenden Aktion |
| Aktiv | 24 | Kontrollkästchen 16 |
| Griff | 20 | `dots-six-vertical`, `text_muted`, Mauszeiger „Greifen“ |
| Nummer | 28 | laufende Nummer, `num` 12, `text_muted`, rechtsbündig |
| Symbol | 20 | Symbol der Art, 16 |
| Titel | flexibel, mindestens 96 | Art in Worten, `body` |
| Wert | Inhalt, rechtsbündig | wichtigster Parameter, `num` bzw. Tastenkappe bzw. Text in Anführungszeichen |
| Aktionen | 2 × 28 | Duplizieren, Löschen. Sichtbar bei Hover und bei Auswahl. |

Abstand zwischen Spalten 4, Innenabstand links 4, rechts 8. Zustände: normal (transparent), Hover
(`surface_2`), ausgewählt (`surface_3`), aufgeklappt (ausgewählt, darunter das Parameterformular,
eingerückt auf die Titelspalte), laufend (`accent_tint`, Strich links, Titel in `body_strong`),
deaktiviert (Kästchen leer, Titel und Wert `text_disabled`), fehlerhaft (Symbol `warning-circle` in
`red` anstelle des Art-Symbols, Fehlertext als Wert in `red`).

Wartezeilen sind 24 hoch, Titel und Wert in `text_muted`. Sie wirken als Zwischenräume.

**Bewegungsgruppe.** Drei oder mehr direkt aufeinanderfolgende Aktionen der Art Mausbewegung werden
als eine Zeile gezeigt: `caret-right`, Titel „Mausbewegung“, Wert „48 Punkte, 1,2 s“. Die Nummer ist
die der ersten enthaltenen Aktion. Ein Klick auf den Pfeil klappt die einzelnen Zeilen auf. Löschen,
Duplizieren, Aktivieren und Ziehen wirken auf alle enthaltenen Aktionen. Das ist reine Darstellung,
das Modell bleibt eine flache Liste.

**Makrozeile in der Liste.** Höhe 52, Innenabstand 8 oben und unten, 12 links und rechts, unten 1 px
`border`. Links zwei Zeilen: Name in `body_strong`, darunter Meta in `caption`, `text_muted`. Rechts,
vertikal mittig: Tastenkappe des Hotkeys (höchstens 140 breit) oder „Kein Hotkey“ in `caption`,
`text_muted`, dann Symbolknopf Start (während dieses Makro läuft: Stopp), dann Symbolknopf Mehr. Der
Name wird gekürzt, nie die Tastenkappe. Zustände wie bei der Aktionszeile, „laufend“ ebenso mit Strich und `accent_tint`.

**Positionszeile.** Höhe 36 in einem Kasten mit Rahmen `border` und `radius_l`. Griff 20, Nummer 20,
„X“, Zahlenfeld 72, „Y“, Zahlenfeld 72, Symbolknopf `x`. Die Position, die der Klicker gerade
anfährt (`Status::position`), bekommt `accent_tint` und den Strich links.

### 7.7 Rückmeldungen

| Komponente | Maße und Aussehen | Einsatz |
|---|---|---|
| Hinweisbalken | volle Inhaltsbreite, Mindesthöhe 36, Innenabstand 8/12, `radius_m`, Fläche `red_tint` oder `amber_tint`, Symbol 16 in `red` oder `amber`, Text `body` in `text`, optional ein Textknopf rechts | Zustand, der bleibt, bis er behoben ist. Steht oben in der Ansicht, direkt unter dem Statuskopf, 12 Abstand nach unten. |
| Toast | Fläche `overlay`, Rahmen `border`, `radius_l`, `shadow_1`, Innenabstand 8/12, Mindesthöhe 40, höchstens 400 breit, unten mittig, 12 über der Statuszeile | Bestätigung mit „Rückgängig“ (8 s) oder kurze Meldung (5 s). Immer nur einer, ein neuer ersetzt den alten. Nie für Fehler, die Handeln verlangen. |
| Tooltip | Fläche `overlay`, Rahmen `border`, `radius_s`, Innenabstand 6/8, `caption`, höchstens 280 breit, Verzögerung 500 ms | Name eines Symbolknopfs, dazu die Taste als Tastenkappe |
| Menü, Popover | Fläche `overlay`, Rahmen `border`, `radius_l`, `shadow_1`, Innenabstand 4, Zeile 28 mit Symbol 16 links, Breite 200 bis 280 | Profilmenü, Aktion hinzufügen, Zeilenmenü |
| Leerer Zustand | mittig in der Ansicht: Symbol 32 in `text_muted`, 12 Abstand, Titel in `title`, 4 Abstand, ein Satz in `body`, `text_muted`, höchstens 320 breit, 16 Abstand, Schaltflächen | leere Makroliste, leeres Makro, keine Positionen |

Es gibt keine modalen Dialoge. Löschen wird sofort ausgeführt und per Toast rückgängig gemacht.

---

## 8. Ansichten und Wireframes

Zeichen in den Skizzen: `[ … ]` Feld oder Schaltfläche, `[(a)| b ]` Segmentschalter mit Auswahl a,
`v` Dropdown, `(-o)` Schalter an, `(o-)` Schalter aus, `[x]` Kontrollkästchen an, `::` Ziehgriff,
`>` Start, `#` Stopp, `(o)` Aufnahme, `(+)` Fadenkreuz, `(*)` Zahnrad oder gefüllter Takt-Punkt,
`...` Mehr-Menü, `[F6]` Tastenkappe. Die Skizzen zeigen 480 px Breite.

### 8.1 Rahmen, Klicker im Leerlauf

```text
┌──────────────────────────────────────────────────────────┐
│ [=] Universal Autoclicker                     _   []   X │
├──────────────────────────────────────────────────────────┤
│  Klicker     Makros                                  (*) │
│  =======                                                 │
├──────────────────────────────────────────────────────────┤
│  ( ) Bereit                              ┌────────────┐  │
│  Linksklick alle 100 ms am Mauszeiger    │ >  Starten │  │
│                                          └────────────┘  │
├──────────────────────────────────────────────────────────┤
│  Profil       [ Standard                    v ]  [ ... ] │
│                                                          │
│  Aktion                                                  │
│  Eingabe      [(Maus)| Tastatur ]                        │
│  Maustaste    [ Links                       v ]          │
│  Klickart     [(Einfach)| Doppelt ]                      │
│                                                          │
│  Intervall                                               │
│  Alle         [    100 ] [ ms v ]   10 pro Sekunde       │
│  Zufall       ± [      0 ] ms                            │
│                                                          │
│  Position                                                │
│  Ort          [(Mauszeiger)| Feste Positionen ]          │
│                                                          │
│  Start und Ende                                          │
│  Vorlauf      [      0 ] s                               │
│  Stoppen      [(Manuell)| Anzahl | Dauer ]               │
├──────────────────────────────────────────────────────────┤
│ [F6] Start/Stopp  [F9] Aufnahme  [Strg+Alt+Esc] Not-Stopp│
└──────────────────────────────────────────────────────────┘
```

Felder der Ansicht Klicker

| Feld | Control | Werte, Bereich | Modell |
|---|---|---|---|
| Profil | Dropdown plus Symbolknopf Mehr. Das Dropdown füllt die Feldspalte abzüglich 32 für den Symbolknopf, höchstens 240. | Profile nach Name. Menü: Neues Profil, Duplizieren, Umbenennen, Auf Standardwerte zurücksetzen, Löschen (nicht beim letzten Profil). | `profiles`, `active_profile` |
| Eingabe | Segmentschalter | Maus, Tastatur | `Target` |
| Maustaste | Dropdown | Links, Rechts, Mitte, Seitentaste 1 (Zurück), Seitentaste 2 (Vor) | `Target::Mouse` |
| Taste | Tastenfeld | eine Taste, Zusatztasten erlaubt. Ersetzt die Zeile Maustaste, wenn Eingabe = Tastatur. | `Target::Key` |
| Klickart | Segmentschalter | Einfach, Doppelt | `double` |
| Alle | Zahlenfeld plus Einheit | 1 ms bis 24 h. Einheiten ms, s, min. Daneben die Rate: „10 pro Sekunde“, unter einem pro Sekunde „12 pro Minute“. | `interval_ms` |
| Zufall | Zahlenfeld mit „±“ davor und „ms“ dahinter | 0 bis Intervall minus 1 ms. Bei Werten über 0 steht daneben der Bereich: „80–120 ms“. | `jitter_ms` |
| Ort | Segmentschalter | Mauszeiger, Feste Positionen | `use_positions` |
| Vorlauf | Zahlenfeld, Einheit „s“ fest | 0 bis 60 s | `start_delay_ms` |
| Stoppen | Segmentschalter | Manuell, Anzahl, Dauer | `Limit` |
| Anzahl | Zahlenfeld (Breite 96), dahinter „Klicks“ bzw. „Tastendrücke“ | 1 bis 1.000.000.000. Erscheint unter „Stoppen“. | `Limit::Count` |
| Dauer | Zahlenfeld plus Einheit s, min, h | 1 s bis 24 h. Erscheint unter „Stoppen“. | `Limit::Seconds` |

Die Einheit des Intervalls ist reiner Anzeigezustand: Beim Laden wird die größte Einheit gewählt, in
der der Wert ganzzahlig ist. Unter 10 ms erscheint unter der Zeile der Hinweis „Unter 10 ms reagieren
manche Programme nicht mehr zuverlässig.“ in `caption`, `text_muted`. Er blockiert nichts.

Bearbeiten eines Profilnamens: „Umbenennen“ macht aus dem Dropdown ein Textfeld mit dem markierten
Namen. Eingabe übernimmt, Esc verwirft. 1 bis 40 Zeichen, doppelte Namen bekommen „(2)“ angehängt.

Variante Tastatur

```text
│  Aktion                                                  │
│  Eingabe      [ Maus |(Tastatur)]                        │
│  Taste        [ [F]                          x ]         │
│  Klickart     [(Einfach)| Doppelt ]                      │
```

Variante feste Positionen, mit Zufall und Anzahl

```text
│  Intervall                                               │
│  Alle         [    100 ] [ ms v ]   10 pro Sekunde       │
│  Zufall       ± [     20 ] ms       80–120 ms            │
│                                                          │
│  Position                                                │
│  Ort          [ Mauszeiger |(Feste Positionen)]          │
│  ┌────────────────────────────────────────────────────┐  │
│  │ ::  1    X [   1280 ]    Y [    720 ]           x  │  │
│  │ ::  2    X [    640 ]    Y [    355 ]           x  │  │
│  └────────────────────────────────────────────────────┘  │
│  [ (+) Position wählen ]                                 │
│  Pro Intervall wird die nächste Position angeklickt,     │
│  danach wieder die erste.                                │
│                                                          │
│  Start und Ende                                          │
│  Vorlauf      [      3 ] s                               │
│  Stoppen      [ Manuell |(Anzahl)| Dauer ]               │
│               [    5000 ] Klicks                         │
```

Die Positionsliste nutzt die volle Inhaltsbreite. Zeilen lassen sich am Griff ziehen. Ohne Position
steht im Kasten der leere Zustand in Kurzform: „Noch keine Position“ und darunter „Wähle eine Stelle
am Bildschirm aus.“ Liegt eine Position außerhalb aller Bildschirme, steht unter ihrer Zeile der
Fehlertext „Liegt außerhalb aller Bildschirme.“

### 8.2 Makros, Liste

```text
├──────────────────────────────────────────────────────────┤
│  ( ) Bereit                              ┌────────────┐  │
│  Makro „Login-Ablauf“, 12 Aktionen       │ >  Starten │  │
│                                          └────────────┘  │
├──────────────────────────────────────────────────────────┤
│  [ + Neues Makro ]  [ (o) Aufnehmen ]                    │
│                                                          │
│  Login-Ablauf                 [Strg+Umschalt+1]  >  ...  │
│  12 Aktionen, 4,2 s                                      │
│ ──────────────────────────────────────────────────────── │
│  Formular ausfüllen                  Kein Hotkey  >  ... │
│  31 Aktionen, 18,5 s                                     │
│ ──────────────────────────────────────────────────────── │
│  Aufnahme 12.12.2026 14:30           Kein Hotkey  >  ... │
│  Keine Aktionen                                          │
│ ──────────────────────────────────────────────────────── │
```

- Ein Klick wählt ein Makro aus (Ziel des Statuskopfs). Doppelklick oder Eingabe öffnet den Editor.
- Beim Öffnen der Ansicht ist das zuletzt gewählte Makro ausgewählt, sonst das erste.
- Der Symbolknopf Start in der Zeile startet dieses Makro direkt.
- Mehr-Menü der Zeile: Öffnen, Umbenennen, Duplizieren, Makro löschen (in `red`, unten, mit Trenner).
- „Aufnehmen“ legt ein neues Makro „Aufnahme TT.MM.JJJJ HH:MM“ an und nimmt hinein auf.
- „Neues Makro“ legt „Makro N“ an und öffnet den Editor mit markiertem Namen.

Leer

```text
│                                                          │
│                        [Symbol]                          │
│                    Noch keine Makros                     │
│      Nimm deine Eingaben auf oder stelle ein Makro       │
│           aus einzelnen Aktionen zusammen.               │
│                                                          │
│    [ (o) Aufnahme starten ]  [ Leeres Makro erstellen ]  │
│                                                          │
```

Im leeren Zustand zeigt der Statuskopf „Bereit“ und „Kein Makro ausgewählt“, die Schaltfläche Starten
ist deaktiviert. Die Schaltflächen oben entfallen, sie stehen im leeren Zustand selbst.

### 8.3 Makro-Editor

```text
├──────────────────────────────────────────────────────────┤
│  ( ) Bereit                              ┌────────────┐  │
│  Makro „Login-Ablauf“, 12 Aktionen       │ >  Starten │  │
│                                          └────────────┘  │
├──────────────────────────────────────────────────────────┤
│  [<] Login-Ablauf                                    ... │
│  [ + Aktion v ]  [ (o) Aufnehmen ]           12 Aktionen │
├──────────────────────────────────────────────────────────┤
│  Hotkey          [ [Strg+Umschalt+1]            x ]      │
│  Wiederholungen  [      3 ]   [ ] Endlos                 │
│  Tempo           [    100 ] %                            │
│                                                          │
│  [x] ::  1  Linksklick                     X 640  Y 355  │
│  [x] ::  2  Warten                               250 ms  │
│  [x] ::  3  Text eingeben             „max@beispiel.de“  │
│  [x] ::  4  Taste                                 [Tab]  │
│  [ ] ::  5  Warten                                  1 s  │
│  [x] ::  6  > Mausbewegung             48 Punkte, 1,2 s  │
│  [x] :: 54  Linksklick                     X 902  Y 610  │
```

Kopf des Editors

| Element | Beschreibung |
|---|---|
| Zurück | Symbolknopf `caret-left`, Tooltip „Makros“ mit Tastenkappe `Alt+Links`. Führt zur Liste. |
| Name | `title`, 4 rechts neben Zurück. Klick, F2 oder „Umbenennen“ im Mehr-Menü macht daraus ein Textfeld. 1 bis 40 Zeichen. Zu lange Namen werden gekürzt. |
| Mehr-Menü | Umbenennen, Duplizieren, Makro löschen |
| Werkzeugzeile | „Aktion“ öffnet ein Menü mit den sechs Arten. „Aufnehmen“ startet die Aufnahme in dieses Makro. Rechts die Zahl der Aktionen in `caption`, `text_muted`. |
| Hotkey | Tastenfeld, siehe 9.6. Leer zeigt den Platzhalter „Hotkey festlegen“. |
| Wiederholungen | Zahlenfeld 1 bis 100.000 und Kontrollkästchen „Endlos“. Mit Endlos ist das Zahlenfeld deaktiviert (`repeat = 0`). |
| Tempo | Zahlenfeld 10 bis 1.000, Einheit „%“. 100 % ist Originaltempo (`speed = 1.0`). Wirkt auf Wartezeiten und Mausbewegungen. |

Aufteilung: Namenszeile (28) und Werkzeugzeile (28) stehen fest, mit 16 Rand oben, 8 dazwischen und
einer Trennlinie in `border` 8 darunter. Alles Weitere liegt in einem Scrollbereich: zuerst Hotkey,
Wiederholungen und Tempo, nach 16 Abstand die Aktionsliste. So bleiben Hinzufügen und Aufnehmen
auch bei langen Listen erreichbar, und die Liste bekommt die ganze Höhe, sobald die drei Felder
weggescrollt sind. Die Labelspalte bleibt 112 breit, „Wiederholungen“ passt hinein.

Aktionsarten und Parameter

| Art | Parameter im aufgeklappten Zustand | Standard bei „Aktion hinzufügen“ | Zeile: Titel und Wert | Modell |
|---|---|---|---|---|
| Mausklick | Maustaste (Dropdown). Art (Dropdown: Einfach, Doppelt, Drücken, Loslassen). Ort (Segment: Mauszeiger, Feste Position), bei fester Position X, Y und „Wählen“. | Links, Einfach, Mauszeiger | „Linksklick“, „Doppelklick rechts“, „Linke Maustaste drücken“. Wert „X 640  Y 355“ oder „am Mauszeiger“. | `Click` |
| Mausbewegung | Ziel X, Y und „Wählen“. Dauer in ms, 0 bis 60.000. | aktuelle Mausposition, 0 ms | „Mausbewegung“, Wert „X 640  Y 355, 200 ms“ | `Move` |
| Scrollen | Richtung (Dropdown: Hoch, Runter, Links, Rechts). Rasten 1 bis 100. | Runter, 3 | „Scrollen“, Wert „3 Rasten runter“ | `Scroll` |
| Taste | Taste (Tastenfeld, mit Zusatztasten). Art (Dropdown: Tippen, Doppelt tippen, Drücken, Loslassen). | leer, Tippen | „Taste“, „Taste drücken“, „Taste loslassen“. Wert als Tastenkappe. | `Key` |
| Text eingeben | Text, mehrzeilig, bis 10.000 Zeichen | leer | „Text eingeben“, Wert die ersten 24 Zeichen in Anführungszeichen, Zeilenumbruch als „↵“ | `Text` |
| Warten | Dauer mit Einheit ms, s, min (1 ms bis 24 h). Zufall ± in ms. | 500 ms, 0 | „Warten“, Wert „250 ms“, mit Zufall „250 ms ± 50“ | `Wait` |

Hat eine aufgenommene Scroll-Aktion Werte in beiden Achsen, zeigt die Zeile beide („3 runter, 1
rechts“). Das Formular zeigt die größere Achse. Wird die Richtung geändert, wird die andere Achse 0.

Aufgeklappte Zeile

```text
│ ▌[x] ::  1  Linksklick              X 640  Y 355  [d][t] │
│             Maustaste  [ Links                  v ]      │
│             Art        [ Einfach                v ]      │
│             Ort        [ Mauszeiger |(Feste Position)]   │
│             X [    640 ]   Y [    355 ]   [ (+) Wählen ] │
│  [x] ::  2  Warten                               250 ms  │
```

`[d]` Duplizieren, `[t]` Löschen. Die Parameter stehen eingerückt auf der Titelspalte, Labelbreite
dort 80. Es ist immer höchstens eine Zeile aufgeklappt.

Bedienung der Liste

| Handlung | Maus | Tastatur |
|---|---|---|
| Auswählen | Klick auf die Zeile | Pfeil hoch, Pfeil runter |
| Mehrere auswählen | Strg+Klick, Umschalt+Klick | Umschalt+Pfeil, Strg+A |
| Parameter auf- und zuklappen | Klick auf die ausgewählte Zeile oder Doppelklick | Eingabe, Esc klappt zu |
| Aktivieren, deaktivieren | Kontrollkästchen | Leertaste |
| Hinzufügen | „Aktion“, Eintrag wählen | Einfg öffnet das Menü |
| Duplizieren | Symbolknopf in der Zeile, Zeilenmenü | Strg+D |
| Löschen | Symbolknopf in der Zeile, Zeilenmenü | Entf |
| Umsortieren | am Griff ziehen. Eine 2 px hohe Linie in `accent` zeigt die Einfügestelle. | Alt+Pfeil hoch, Alt+Pfeil runter |
| Rückgängig, Wiederholen | Toast nach dem Löschen | Strg+Z, Strg+Y |
| Zeilenmenü | Rechtsklick | Umschalt+F10 oder Menütaste |

- Eine neue Aktion wird hinter der Auswahl eingefügt, ohne Auswahl am Ende. Sie ist danach
  ausgewählt und aufgeklappt, der Fokus steht im ersten Parameter.
- Zeilenmenü: Duplizieren, Aktivieren bzw. Deaktivieren, Nach oben, Nach unten, Löschen.
- Löschen zeigt den Toast „Aktion gelöscht“ bzw. „3 Aktionen gelöscht“ mit „Rückgängig“.
- Rückgängig gilt je Makro für alle Änderungen an der Aktionsliste, 50 Schritte, bis die App endet.
- Während eines Laufs oder einer Aufnahme ist der Editor gesperrt, siehe 9.3.

Makro läuft

```text
├──────────────────────────────────────────────────────────┤
│  (*) Läuft   Login-Ablauf   00:00:04     ┌────────────┐  │
│  Aktion 2 von 12   Durchlauf 1 von 3     │ #  Stoppen │  │
│                                          └────────────┘  │
│========--------------------------------------------------│
├──────────────────────────────────────────────────────────┤
│  [x] ::  1  Linksklick                     X 640  Y 355  │
│ ▌[x] ::  2  Warten   ======------                250 ms  │
│  [x] ::  3  Text eingeben             „max@beispiel.de“  │
```

- Die laufende Zeile hat `accent_tint`, den Strich links und den Titel in `body_strong`.
- Bei Warten und Mausbewegung füllt sich in der Zeile zwischen Titel und Wert eine 2 px hohe Linie
  in Echtzeit (`action_started`, `action_duration`).
- Die Ansicht folgt der laufenden Zeile. Scrollt der Nutzer selbst, endet das Folgen, und über der
  Statuszeile erscheint mittig die Schaltfläche „Zur aktiven Aktion“ (Sekundärknopf mit `shadow_1`).
  Ein Klick darauf nimmt das Folgen wieder auf. Ein neuer Lauf beginnt immer mit Folgen.
- Liegt die laufende Aktion in einer zugeklappten Bewegungsgruppe, wird die Gruppenzeile markiert.
- Die Fortschrittslinie im Statuskopf zeigt den Anteil der erledigten Aktionen im aktuellen Durchlauf.
- In der Makroliste hat das laufende Makro dieselbe Markierung.

Leeres Makro

```text
│  [<] Makro 4                                         ... │
│  [ + Aktion v ]  [ (o) Aufnehmen ]        Keine Aktionen │
├──────────────────────────────────────────────────────────┤
│  Hotkey          [ Hotkey festlegen               ]      │
│  Wiederholungen  [      1 ]   [ ] Endlos                 │
│  Tempo           [    100 ] %                            │
│                                                          │
│                        [Symbol]                          │
│                  Dieses Makro ist leer                   │
│   Füge eine Aktion hinzu oder nimm deine Eingaben auf.   │
│                                                          │
```

### 8.4 Aufnahme

```text
├──────────────────────────────────────────────────────────┤
│  (o) Nimmt auf   00:00:09                ┌────────────┐  │
│  14 Aktionen                             │ #  Beenden │  │
│                                          └────────────┘  │
├──────────────────────────────────────────────────────────┤
│  [<] Aufnahme 12.12.2026 14:30                       ... │
│  [ + Aktion v ]  [ (o) Aufnehmen ]   Während der Aufnah… │
├──────────────────────────────────────────────────────────┤
│  …                                                       │
│  [x] :: 12  Linksklick                     X 640  Y 355  │
│  [x] :: 13  Warten                               420 ms  │
│  [x] :: 14  Taste                                 [Tab]  │
├──────────────────────────────────────────────────────────┤
│ [F9] Beenden  [Strg+Alt+Esc] Not-Stopp                   │
└──────────────────────────────────────────────────────────┘
```

Neue Aktionen erscheinen unten, die Liste bleibt am Ende stehen. Die Werkzeugzeile ist deaktiviert,
rechts steht der Sperrhinweis (in der Skizze abgeschnitten). Einzelheiten in Abschnitt 10.

### 8.5 Einstellungen

```text
│  Einstellungen                                           │
│                                                          │
│  Globale Hotkeys                                         │
│  Klicker starten/stoppen   [ [F6]                   x ]  │
│  Aufnahme starten/beenden  [ [F9]                   x ]  │
│  Not-Stopp                 [ [Strg+Alt+Esc]           ]  │
│  Stoppt sofort alles: Klicker, Makro, Aufnahme und       │
│  Vorlauf.                                                │
│  [ Standard-Hotkeys wiederherstellen ]                   │
│                                                          │
│  Aufnahme                                                │
│  Mausbewegung aufnehmen                            (o-)  │
│  Zeichnet den ganzen Weg des Mauszeigers auf.            │
│                                                          │
│  Fenster                                                 │
│  Schließen minimiert in den Infobereich            (-o)  │
│                                                          │
│  Darstellung                                             │
│  Sprache       [ System                       v ]        │
│  Design        [(System)| Hell | Dunkel ]                │
│  Animationen   [(System)| An | Reduziert ]               │
│                                                          │
│  Über                                                    │
│  Universal Autoclicker 0.1.0                             │
│  [ Lizenzen anzeigen ]  [ Datenordner öffnen ]           │
```

- In den Hotkey-Zeilen ist die Labelspalte 176 breit, das Tastenfeld 168 bis 200.
- Der Not-Stopp hat kein `x`: Er lässt sich ändern, aber nicht leeren.
- Schalterzeilen: Label links, darf umbrechen, Schalter rechtsbündig. Ein Hinweis steht in `caption`,
  `text_muted` direkt darunter.
- Sprache: System, Deutsch, English. „System“ folgt der Windows-Anzeigesprache: Deutsch bei `de*`,
  sonst Englisch. Der Wechsel wirkt sofort, ohne Neustart.
- Design: System folgt Windows und wechselt mit, wenn Windows wechselt.
- Animationen: System folgt der Windows-Einstellung „Animationseffekte“.
- „Lizenzen anzeigen“ öffnet an Stelle der Einstellungen eine Textansicht mit „‹ Einstellungen“.
- Alles wirkt sofort. Es gibt kein Speichern und kein Abbrechen.

### 8.6 Position wählen

```text
├──────────────────────────────────────────────────────────┤
│  (+) Position wählen                                     │
│  X 1280  Y 720        Klicke auf die Zielstelle          │
│                                                          │
├──────────────────────────────────────────────────────────┤
│  …                                                       │
├──────────────────────────────────────────────────────────┤
│ [Esc] Abbrechen  [Umschalt] + Klick weitere Position     │
└──────────────────────────────────────────────────────────┘
```

- Auslöser: „Position wählen“ im Klicker, „Wählen“ in einer Aktion.
- Die Positionswahl läuft über `hooks::Mode::PickPosition`: Der nächste Linksklick wird abgefangen
  und als Position übernommen, Esc bricht ab. Es gibt kein Overlay.
- Solange gewählt wird, liegt das Fenster im Vordergrund aller Fenster (`WindowLevel::AlwaysOnTop`)
  und zeigt im Statuskopf die Koordinaten des Mauszeigers in `num_lg`, aktualisiert mit 30 Bildern
  pro Sekunde. Danach gilt wieder die vorherige Fensterebene.
- Der Statuskopf ist in `amber_tint` getönt und hat keine Schaltfläche, weil auch ein Klick ins
  eigene Fenster als Position zählt. Abbrechen geht nur mit Esc.
- Nur im Klicker: Ist beim Klick Umschalt gedrückt, wird die Position übernommen und die Wahl läuft
  weiter. Ohne Umschalt endet sie nach dem Klick.
- Nach der Übernahme blitzt die neue Zeile auf (Animation A16), die Ansicht scrollt zu ihr.

---

## 9. Zustände und Regeln

### 9.1 Zustandsautomat

Genau ein Zustand zur selben Zeit.

| Zustand | Beginn | Ende |
|---|---|---|
| Leerlauf | Start der App, Ende jedes anderen Zustands | |
| Vorlauf | Klicker wird gestartet und `start_delay_ms` > 0 (`Status::starts_at` gesetzt) | Zeit abgelaufen → Läuft. Stoppen, Esc im Fenster, Hotkey, Not-Stopp → Leerlauf. |
| Läuft, Klicker | Start ohne Vorlauf oder Ende des Vorlaufs | Stoppen, Hotkey, Not-Stopp, Grenze erreicht → Leerlauf |
| Läuft, Makro | Start per Schaltfläche, Zeilenknopf, Hotkey des Makros oder Tray | Stoppen, Hotkey des Makros, Not-Stopp, letzte Wiederholung fertig → Leerlauf |
| Nimmt auf | „Aufnehmen“, Hotkey, Tray | Beenden, Hotkey, Not-Stopp → Leerlauf |
| Position wählen | „Position wählen“, „Wählen“ | Klick, Esc, Not-Stopp → Leerlauf |
| Pausiert | erst ab Version 0.2, siehe Abschnitt 17 | |

Regeln

- Ein Start, während etwas anderes läuft, wird nicht ausgeführt. Ist das Fenster sichtbar, erscheint
  der Toast „Es läuft bereits: Klicker.“ Der eigene Hotkey eines laufenden Makros stoppt es.
- Der Not-Stopp führt aus jedem Zustand in den Leerlauf und klappt offene Menüs zu.
- Ende durch erreichte Grenze: Toast „Fertig: 5.000 Klicks in 08:20.“, nur bei sichtbarem Fenster.
- Start per Schaltfläche und Start per Hotkey verhalten sich gleich, auch beim Vorlauf.
- Kein Start ohne aktiven Not-Stopp-Hotkey, siehe 9.4.

### 9.2 Statuskopf je Zustand

| Zustand | Fläche | Takt-Punkt | Zeile 1 | Zeile 2 | Schaltfläche |
|---|---|---|---|---|---|
| Leerlauf, Ziel Klicker | `surface` | leerer Ring | „Bereit“ in `text` | Zusammenfassung, z. B. „Linksklick alle 100 ms am Mauszeiger“ | „Starten“ (Start) |
| Leerlauf, Ziel Makro | `surface` | leerer Ring | „Bereit“ | „Makro „Login-Ablauf“, 12 Aktionen“ | „Starten“ |
| Leerlauf, kein Makro | `surface` | leerer Ring | „Bereit“ | „Kein Makro ausgewählt“ | „Starten“, deaktiviert |
| Vorlauf | `amber_tint` | entfällt, stattdessen links die Sekundenzahl in `countdown` mit Ring, 48 × 48, 12 Abstand zum Text | „Startet in 3 s“ in `amber` | Tastenkappe `[Esc]` und „bricht ab“ in `caption` | „Abbrechen“ (Stopp-Stil) |
| Läuft, Klicker | `accent_tint` | gefüllt `accent`, pulsiert im Takt | „Läuft“ in `accent`, Laufzeit | Zähler: „1.234“ in `num_lg`, „Klicks“ in `caption`. Mit Grenze Anzahl dahinter „von 5.000“. Mit Grenze Dauer dahinter „noch 00:42“. | „Stoppen“ (Stopp) |
| Läuft, Makro | `accent_tint` | gefüllt `accent` | „Läuft“, Makroname in `body` (gekürzt), Laufzeit | „Aktion 7 von 12“, 16 Abstand, „Durchlauf 2 von 5“ bzw. „Durchlauf 2“ bei Endlos. Beides in `body`, Zahlen in `num`. | „Stoppen“ |
| Nimmt auf | `red_tint` | gefüllt `red`, blinkt langsam | „Nimmt auf“ in `red`, Laufzeit | „14“ in `num_lg`, „Aktionen“ in `caption` | „Beenden“ (Stopp) |
| Position wählen | `amber_tint` | Fadenkreuz-Symbol 16 in `amber` | „Position wählen“ in `amber` | „X 1280  Y 720“ in `num_lg`, 16 Abstand, „Klicke auf die Zielstelle“ in `caption` | keine |
| Pausiert (ab 0.2) | `amber_tint` | Pausen-Symbol in `amber` | „Pausiert“ in `amber`, Laufzeit steht | Zähler wie beim Lauf | „Fortsetzen“ (Start), Nebenknopf Stopp |

Fortschrittslinie am unteren Rand: Klicker mit Grenze Anzahl (Klicks durch Anzahl) oder Dauer
(verstrichen durch Dauer), Makro (erledigte Aktionen im Durchlauf). Ohne Grenze keine Linie.

Vorlauf als Skizze

```text
├──────────────────────────────────────────────────────────┤
│  ┌───┐  Startet in 3 s                   ┌────────────┐  │
│  │ 3 │  [Esc] bricht ab                  │  Abbrechen │  │
│  └───┘                                   └────────────┘  │
├──────────────────────────────────────────────────────────┤
```

Klicker läuft, mit Grenze

```text
├──────────────────────────────────────────────────────────┤
│  (*) Läuft   00:00:12                    ┌────────────┐  │
│  1.234 Klicks  von 5.000                 │ #  Stoppen │  │
│                                          └────────────┘  │
│==============--------------------------------------------│
├──────────────────────────────────────────────────────────┤
```

Zusammenfassung im Leerlauf, zusammengesetzt aus drei Teilen (Texte in Abschnitt 14):

| Einstellung | Deutsch | Englisch |
|---|---|---|
| Maus links, einfach, 100 ms, Mauszeiger | Linksklick alle 100 ms am Mauszeiger | Left click every 100 ms at the pointer |
| Maus rechts, doppelt, 2 s, 3 Positionen | Doppelklick rechts alle 2 s an 3 festen Positionen | Right double click every 2 s at 3 fixed positions |
| Taste F, einfach, 500 ms | Taste F alle 500 ms | Key F every 500 ms |

### 9.3 Sperren während eines Laufs

In Vorlauf, Läuft und Nimmt auf gilt:

- Navigation, Scrollen, Auswählen in Listen, Auf- und Zuklappen bleiben möglich.
- Alle Felder der Ansicht Klicker sind deaktiviert, ebenso Profilwechsel. Im Makro-Editor sind
  Hinzufügen, Löschen, Umsortieren, Parameter, Hotkey, Wiederholungen und Tempo deaktiviert. Das gilt
  für jeden Lauf, nicht nur für das laufende Makro.
- Der Grund steht sichtbar in `caption`, `text_muted`: „Während des Laufs gesperrt.“ bzw. „Während
  der Aufnahme gesperrt.“ Er nimmt keinen eigenen Platz ein. Im Klicker steht er rechtsbündig in der
  Zeile der Abschnittsüberschrift „Aktion“, im Editor rechts in der Werkzeugzeile anstelle der
  Aktionszahl. Dadurch springt beim Start nichts.
- Einstellungen bleiben änderbar, mit Ausnahme der Hotkeys.

### 9.4 Start nicht möglich

Die Schaltfläche „Starten“ ist deaktiviert, und oben in der Ansicht steht ein Hinweisbalken mit dem
Grund. Er verschwindet, sobald der Grund behoben ist.

| Grund | Balken | Text | Aktion im Balken |
|---|---|---|---|
| Not-Stopp-Hotkey nicht aktiv | rot | Der Not-Stopp-Hotkey ist nicht aktiv. Ohne ihn lässt sich ein Lauf nicht sicher abbrechen. | Hotkeys öffnen |
| Feste Positionen gewählt, Liste leer | bernstein | Lege mindestens eine feste Position fest. | Position wählen |
| Eingabe Tastatur, keine Taste | bernstein | Wähle die Taste, die gedrückt werden soll. | setzt den Fokus ins Tastenfeld |
| Makro ohne aktive Aktion | bernstein | Das Makro enthält keine aktiven Aktionen. | keine |
| Aktionen unvollständig (Taste ohne Taste, Text leer, Position außerhalb) | bernstein | 2 Aktionen sind unvollständig. | Erste anzeigen (wählt aus, klappt auf, scrollt hin) |

Der Not-Stopp-Balken erscheint in jeder Ansicht. Wird ein Start per Hotkey oder Tray verlangt,
während ein Grund vorliegt, startet nichts. Ist das Fenster verborgen, meldet eine
Windows-Benachrichtigung den Grund in einem Satz.

### 9.5 Leere Listen

| Ort | Titel | Text | Aktionen |
|---|---|---|---|
| Makroliste | Noch keine Makros | Nimm deine Eingaben auf oder stelle ein Makro aus einzelnen Aktionen zusammen. | Aufnahme starten, Leeres Makro erstellen |
| Aktionsliste | Dieses Makro ist leer | Füge eine Aktion hinzu oder nimm deine Eingaben auf. | die Werkzeugzeile darüber |
| Positionsliste | Noch keine Position | Wähle eine Stelle am Bildschirm aus. | Position wählen (unter dem Kasten) |
| Tray-Untermenü Makro | „Keine Makros vorhanden“, deaktivierter Eintrag | | |

### 9.6 Tastenfeld und Hotkey-Konflikte

Ablauf im Tastenfeld

1. Ruhe: zeigt die Tastenkappe oder den Platzhalter („Hotkey festlegen“ bzw. „Taste drücken …“).
2. Klick oder Eingabe startet das Zuhören: Rahmen `accent`, pulsierend, Text „Tastenkombination
   drücken …“. Bereits gehaltene Zusatztasten erscheinen sofort, etwa „Strg+Umschalt+…“.
3. Der erste Tastendruck, der keine Zusatztaste ist, legt die Kombination fest und beendet das
   Zuhören. Die Erfassung läuft über `hooks::Mode::CaptureKey`, der Tastendruck erreicht kein anderes
   Programm.
4. Esc ohne Zusatztaste bricht ab und lässt den alten Wert stehen. Ein Klick außerhalb ebenso.
5. Das `x` im Feld leert den Wert. Entf oder Rücktaste im fokussierten, nicht zuhörenden Feld auch.
6. Während des Zuhörens sind alle globalen Hotkeys der App abgemeldet. Sonst würde eine vergebene
   Kombination ihre Funktion auslösen, statt als Konflikt zu erscheinen.

Im Klicker und in der Aktion Taste wird eine Taste erfasst, die gesendet wird. Dort ist jede Taste
erlaubt, auch ohne Zusatztaste, und es gibt nur die Prüfung „Selbstauslösung“.

Prüfungen für Hotkeys, in dieser Reihenfolge. Fehler werden nicht übernommen: Das Feld zeigt die
versuchte Kombination mit rotem Rahmen und dem Satz darunter, der gespeicherte Wert bleibt der alte.
Beim nächsten Zuhören oder Verlassen des Felds verschwindet der Fehler. Warnungen werden übernommen.

| Nr. | Fall | Art | Text unter dem Feld | Angebot |
|---|---|---|---|---|
| 1 | Windows-Taste enthalten, F12 allein, Strg+Alt+Entf, Alt+Tab, Alt+F4, Strg+Esc, Strg+Umschalt+Esc, Druck | Fehler | {Kombination} ist für Windows reserviert. | |
| 2 | Buchstabe, Ziffer, Leertaste, Eingabe, Tab oder Rücktaste ohne Strg oder Alt | Fehler | Buchstaben, Ziffern und Leertaste brauchen Strg oder Alt dazu. | |
| 3 | dieselbe Kombination ist in der App schon vergeben | Fehler | Schon vergeben an „{Besitzer}“. | Textknopf „Hier verwenden“: nimmt sie dem Besitzer weg und setzt sie hier |
| 4 | Kombination ist die Taste, die der Klicker im aktiven Profil sendet | Fehler | Diese Taste drückt der Klicker selbst. | |
| 5 | Windows lehnt die Registrierung ab | Fehler, bleibt bestehen | {Kombination} ist von einem anderen Programm belegt. Wähle eine andere Kombination. | |
| 6 | Strg+Alt mit Buchstabe, Ziffer oder Satzzeichen | Warnung | Strg+Alt entspricht AltGr und kann beim Tippen Zeichen auslösen. | |
| 7 | Strg+C, V, X, Z, Y, A, S, F, P, N, O, W, T | Warnung | {Kombination} ist in vielen Programmen belegt und funktioniert dort dann nicht mehr. | |

„Besitzer“ ist der Name der Funktion („Klicker starten/stoppen“) oder „Makro „Login-Ablauf““.

Fall 5 ist ein Sonderfall: Die Kombination wird gespeichert, ist aber nicht aktiv. Das passiert auch
beim Start der App, wenn ein gespeicherter Hotkey inzwischen belegt ist. Dann gilt:

- Das Feld behält den roten Rahmen und den Satz, bis ein anderer Wert gesetzt ist.
- In der Makroliste trägt die Tastenkappe des Makros ein `warning`-Symbol in `amber`, der Tooltip
  nennt den Satz.
- Die Statuszeile zeigt „1 Hotkey nicht aktiv“ bzw. „3 Hotkeys nicht aktiv“.
- Ist das Fenster beim Start verborgen, erscheint eine Windows-Benachrichtigung.
- Betrifft es den Not-Stopp, greift zusätzlich 9.4.
- Die App versucht die Registrierung erneut, sobald das Fenster den Fokus bekommt.

Skizzen

```text
│  Aufnahme starten/beenden  [ [F6]                   x ]  │
│  (!) Schon vergeben an „Klicker starten/stoppen“.        │
│      Hier verwenden                                      │
```

```text
│  Klicker starten/stoppen   [ [F6]                   x ]  │
│  (!) F6 ist von einem anderen Programm belegt. Wähle     │
│      eine andere Kombination.                            │
```

```text
│  Hotkey          [ [Strg+Alt+Q]                 x ]      │
│  /!\ Strg+Alt entspricht AltGr und kann beim Tippen      │
│      Zeichen auslösen.                                   │
```

### 9.7 Weitere Fehler

| Fall | Darstellung |
|---|---|
| `config.json` war beim Start unlesbar (`storage::load` liefert einen Sicherungspfad) | Hinweisbalken in Rot in jeder Ansicht, bis er mit `x` geschlossen wird: „Die Einstellungen konnten nicht gelesen werden. Die alte Datei wurde gesichert, es gelten die Standardwerte.“ Aktion „Datenordner öffnen“. |
| Speichern schlägt fehl | Hinweisbalken in Rot, bleibt bis zum nächsten erfolgreichen Speichern: „Änderungen konnten nicht gespeichert werden. Prüfe, ob der Datenordner beschreibbar ist.“ Aktion „Erneut versuchen“. |
| Hooks für Aufnahme, Positionswahl oder Tastenerfassung starten nicht (`Session::start` liefert `None`) | Toast: „Die Eingabe-Erfassung ließ sich nicht starten.“ Der Zustand bleibt Leerlauf. |
| Position außerhalb aller Bildschirme | Fehlertext an der Zeile, Start gesperrt nach 9.4 |

---

## 10. Aufnahme

- Aufgenommen werden Mausklicks mit Position, Tastendrücke, Scrollen und die Wartezeiten dazwischen.
  Das ist der Standard.
- Mit dem Schalter „Mausbewegung aufnehmen“ (Einstellungen, `record_mouse_path`) kommt der ganze Weg
  des Mauszeigers dazu. Er erscheint in der Liste als Bewegungsgruppe, nicht als hunderte Zeilen.
- Start: „Aufnehmen“ in der Makroliste (neues Makro), „Aufnehmen“ im Editor (in dieses Makro),
  Hotkey (in das im Editor offene Makro, sonst in ein neues), Tray (neues Makro).
- Im Editor wird hinter der ausgewählten Aktion eingefügt, ohne Auswahl am Ende. Nichts wird ersetzt.
- Es gibt keinen Vorlauf. Die Aufnahme beginnt sofort.
- Während der Aufnahme zeigt der Editor die entstehenden Aktionen live. Dazu wandelt die UI die
  bisher gesammelten Rohereignisse mit `recorder::to_actions` um, höchstens zehnmal pro Sekunde. Eine
  Taste oder Maustaste erscheint, sobald sie losgelassen wurde. Die Liste bleibt am Ende
  stehen (`stick_to_bottom`), jede neue Zeile blendet ein. Wird in ein neues Makro aufgenommen,
  öffnet sich dessen Editor.
- Die Hotkeys der App werden nie aufgenommen (`Mode::Record { ignore }`).
- Wird die Aufnahme mit der Schaltfläche „Beenden“ im Fenster beendet, entfernt die UI den letzten
  aufgenommenen Klick samt der Wartezeit davor, wenn seine Position im eigenen Fenster liegt.
- Nach dem Ende: Die neuen Aktionen sind ausgewählt, die Ansicht steht bei der ersten davon. Toast
  „14 Aktionen aufgenommen“ mit „Rückgängig“.
- Wurde nichts aufgenommen und das Makro eigens für die Aufnahme angelegt, wird es wieder entfernt.
- Ist das Fenster verborgen, zeigt nur das Tray-Icon die Aufnahme an.

---

## 11. Tray

Umsetzung mit dem Crate `tray-icon` (bereits in `Cargo.toml`).

### 11.1 Icon

Ein Zeichen, vier Zustände. Das Zeichen ist einfarbig, der Zustand ein Punkt unten rechts (bei 16 px:
Durchmesser 7, mit 1 px Rand in der Farbe der Taskleiste). Die Form des Punkts unterscheidet
zusätzlich zur Farbe.

| Zustand | Marke | Tooltip (DE) |
|---|---|---|
| Leerlauf | keine | Universal Autoclicker – Bereit |
| Klicker oder Makro läuft, auch Vorlauf | grünes Dreieck `#5FD38D` | Universal Autoclicker – Klicker läuft / Makro „Name“ läuft |
| Nimmt auf | roter Kreis `#FF6F66` | Universal Autoclicker – Aufnahme läuft |
| Not-Stopp-Hotkey nicht aktiv | bernsteinfarbenes Ausrufezeichen `#F0B849` | Universal Autoclicker – Not-Stopp nicht aktiv |

Treffen mehrere Zustände zu, gilt die Reihenfolge Nimmt auf, Läuft, Not-Stopp nicht aktiv, Leerlauf.

Dateien: je Zustand ein Satz in 16, 20, 24 und 32 px, jeweils für dunkle Taskleiste (Zeichen weiß)
und helle Taskleiste (Zeichen `#171B1F`). Die Wahl folgt der Windows-Einstellung für den
Systemmodus, nicht dem Design der App. Ablage: `assets/tray/{idle,run,rec,warn}-{dark,light}-{16,20,24,32}.png`.

### 11.2 Verhalten

| Handlung | Wirkung |
|---|---|
| Linksklick auf das Icon | Fenster zeigen und nach vorn holen. Ist es sichtbar und vorn, verbergen. |
| Rechtsklick | Menü |
| Schließen-Schaltfläche des Fensters | mit „Schließen minimiert in den Infobereich“ (Standard an): Fenster verbergen, Taskleisten-Eintrag verschwindet, Hotkeys bleiben aktiv. Ohne: App beenden. |
| Minimieren-Schaltfläche | normales Minimieren in die Taskleiste |
| Erstes Verbergen | einmalige Windows-Benachrichtigung: „Universal Autoclicker läuft weiter“, „Die Hotkeys bleiben aktiv. Beenden kannst du über das Symbol im Infobereich.“ |
| Beenden | stoppt alles, speichert, entfernt das Icon. Keine Nachfrage. |

Ist das Fenster verborgen, wird die Oberfläche nicht neu gezeichnet. Tray-Icon und Tooltip wechseln
nur bei Zustandswechsel, nicht je Klick.

### 11.3 Menü

```
┌──────────────────────────────────────┐
│ Fenster öffnen                       │   fett, Standardeintrag
├──────────────────────────────────────┤
│ Klicker starten                   F6 │   bei Lauf: Klicker stoppen
│ Aufnahme starten                  F9 │   bei Aufnahme: Aufnahme beenden
│ Makro starten                      > │   Untermenü: Makros nach Name, rechts ihr Hotkey
│ Profil                             > │   Untermenü: Profile, das aktive mit Punkt
├──────────────────────────────────────┤
│ Alles stoppen           Strg+Alt+Esc │
├──────────────────────────────────────┤
│ Einstellungen                        │
│ Beenden                              │
└──────────────────────────────────────┘
```

- Das Menü ist ein natives Windows-Menü und folgt dessen Aussehen.
- Während etwas läuft, sind „Makro starten“ und „Profil“ deaktiviert. Läuft ein Makro, heißt der
  zweite Eintrag „Makro stoppen“ und „Klicker starten“ ist deaktiviert.
- „Alles stoppen“ ist immer aktiv und wirkt wie der Not-Stopp.
- Das Untermenü Makro zeigt höchstens 15 Makros, danach den Eintrag „Alle Makros anzeigen“, der das
  Fenster mit der Ansicht Makros öffnet. Ohne Makros: „Keine Makros vorhanden“, deaktiviert.
- „Einstellungen“ öffnet das Fenster mit der Ansicht Einstellungen.
- Die Texte folgen der Sprache der App.

---

## 12. Tastatur und Hotkeys

### 12.1 Globale Hotkeys, Standardwerte

| Funktion | Standard | Schreibweise für `global_hotkey` | Begründung |
|---|---|---|---|
| Klicker starten/stoppen | F6 | `F6` | Gewohnheit aus verbreiteten Autoklickern, eine Taste |
| Aufnahme starten/beenden | F9 | `F9` | frei von Windows-Funktionen, weit genug von F6 entfernt |
| Not-Stopp | Strg+Alt+Esc | `control+alt+Escape` | mit der linken Hand allein erreichbar, „Esc“ steht für Abbruch, auf Notebooks ohne Fn-Taste. AltGr+Esc löst ihn ebenfalls aus, das ist unschädlich. |
| Pausieren/fortsetzen (ab 0.2) | F7 | `F7` | reserviert, in 0.1 nicht belegen |
| Makro | keiner | | Der Nutzer legt ihn fest. Der Platzhalter schlägt nichts vor. |

`model.rs` hat für den Not-Stopp derzeit `control+shift+F12`. Empfohlen wird die Änderung auf
`control+alt+Escape`: F12 braucht auf vielen Notebooks die Fn-Taste und die Kombination zwei Hände.

Nicht als Standard verwenden: F12 (für Debugger reserviert), F1 bis F5, F10, F11 (in fast jedem
Programm belegt), Kombinationen mit der Windows-Taste, Strg+Alt+Ziffer (auf deutscher Tastatur
AltGr-Zeichen wie `{ [ ] }`).

Verhalten

- Hotkeys wirken systemweit, auch wenn das eigene Fenster den Fokus hat.
- Alle Hotkeys schalten um: derselbe Hotkey startet und stoppt.
- Der Hotkey eines Makros startet es, wenn nichts läuft, und stoppt es, wenn es läuft.
- Vom Makro oder Klicker erzeugte Tastendrücke lösen keine Aufnahme aus (die Hooks verwerfen
  injizierte Eingaben). Ob sie Hotkeys auslösen können, klärt Abschnitt 18.

### 12.2 Tastenkürzel im Fenster

| Kürzel | Wirkung | Wo |
|---|---|---|
| Strg+1 | Ansicht Klicker | überall |
| Strg+2 | Ansicht Makros | überall |
| Strg+Komma | Einstellungen | überall |
| Tab, Umschalt+Tab | nächstes, vorheriges Element. Reihenfolge: Navigation, Statuskopf, Ansicht von oben nach unten, Statuszeile. | überall |
| Eingabe, Leertaste | fokussiertes Element auslösen | überall |
| Esc | in dieser Reihenfolge das Erste, das zutrifft: Zuhören im Tastenfeld beenden, Menü schließen, Texteingabe verwerfen, Vorlauf abbrechen, aufgeklappte Zeile zuklappen, vom Editor zur Liste | überall |
| Alt+Pfeil links | vom Editor zur Liste, von Lizenzen zu Einstellungen | Unteransichten |
| Strg+N | neues Makro | Makros |
| Strg+R | Aufnahme starten bzw. beenden | Makros, Editor |
| F2 | umbenennen | Makroliste, Editor, Profil |
| Eingabe | Makro öffnen bzw. Parameter aufklappen | Listen |
| Entf | löschen, mit Toast „Rückgängig“ | Listen |
| Strg+D | duplizieren | Listen |
| Leertaste | Aktion aktivieren, deaktivieren | Aktionsliste |
| Alt+Pfeil hoch, Alt+Pfeil runter | Zeile verschieben | Aktionsliste, Positionsliste |
| Einfg | Menü „Aktion hinzufügen“ | Editor |
| Strg+A | alle Aktionen auswählen | Aktionsliste |
| Strg+Z, Strg+Y | rückgängig, wiederholen | Editor |
| Umschalt+F10, Menütaste | Zeilenmenü | Listen |
| Strg+Plus, Strg+Minus, Strg+0 | Zoom | überall |

Tooltips von Symbolknöpfen nennen das Kürzel als Tastenkappe. Tastennamen sind lokalisiert:

| Taste | Deutsch | Englisch |
|---|---|---|
| Control | Strg | Ctrl |
| Shift | Umschalt | Shift |
| Alt | Alt | Alt |
| Windows | Win | Win |
| Escape | Esc | Esc |
| Enter | Eingabe | Enter |
| Space | Leertaste | Space |
| Backspace | Rücktaste | Backspace |
| Delete | Entf | Del |
| Insert | Einfg | Ins |
| Home, End | Pos1, Ende | Home, End |
| Page Up, Page Down | Bild auf, Bild ab | PgUp, PgDn |
| Pfeiltasten | Links, Rechts, Hoch, Runter | Left, Right, Up, Down |
| Print Screen | Druck | PrtSc |
| Ziffernblock | Num 0 bis Num 9 | Num 0 to Num 9 |

Kombinationen werden mit „+“ ohne Leerzeichen geschrieben, Reihenfolge Strg, Alt, Umschalt, Win,
dann die Taste.

---

## 13. Animationen

Grundsätze

- Dauer höchstens 300 ms, außer bei Abläufen, die echte Zeit abbilden (Vorlauf, Wartefortschritt).
- Erscheinen mit Ease-out, Verschwinden mit Ease-in. Kein Überschwingen, kein Federn, kein Schütteln.
- Hover und Gedrückt wechseln sofort. Das Design wechselt sofort.
- Der Puls A6 und die Schleifen A7, A8, A19 laufen nur, solange das Fenster sichtbar ist, und
  fordern Bilder mit höchstens 30 pro Sekunde an (`request_repaint_after(33 ms)`). Im Leerlauf
  zeichnet die App nur bei Eingaben neu.
- Nichts blinkt schneller als dreimal pro Sekunde.
- „Reduziert“ (Einstellung oder Windows): A1 bis A5, A13 bis A18 und A20 haben Dauer 0. A6 bis A8
  und A19 werden zu stehenden Zeichen. A9 zeigt nur die Zahl. A10 bis A12 bleiben, weil sie
  Fortschritt zeigen. A21 bleibt, weil es dem Zeiger folgt.

Easing-Token

| Token | Funktion |
|---|---|
| `ease_out` | `egui::emath::easing::cubic_out` |
| `ease_in` | `egui::emath::easing::cubic_in` |
| `linear` | `egui::emath::easing::linear` |
| `sine` | eigene Funktion `0.5 - 0.5 * cos(2π · t)` für Schleifen |

| Nr. | Was | Auslöser | Dauer | Easing | Umsetzung |
|---|---|---|---|---|---|
| A1 | Strich unter dem aktiven Tab gleitet zum neuen Tab | Ansichtswechsel | 180 ms | `ease_out` | eigener Tween für x und Breite, Painter-Rechteck |
| A2 | Neue Ansicht blendet ein | Ansichtswechsel | 120 ms | `linear` | `ui.set_opacity(t)`. Die alte Ansicht wird nicht mehr gezeichnet. |
| A3 | Editor kommt von rechts, Liste von links | Makro öffnen, zurück | 160 ms | `ease_out` | Deckkraft 0 → 1 und x-Versatz 16 → 0 bzw. −16 → 0 |
| A4 | Fläche des Statuskopfs wechselt die Tönung | Zustandswechsel | 200 ms | `ease_out` | Farbmischung von alter zu neuer Fläche |
| A5 | Inhalt des Statuskopfs und Schaltfläche wechseln | Zustandswechsel, Zielwechsel | 120 ms | `linear` | Deckkraft 0 → 1 für beide Zeilen, Farbmischung der Schaltfläche |
| A6 | Takt-Punkt: Ring läuft nach außen und verblasst | jeder ausgeführte Klick, höchstens 3 pro Sekunde | 400 ms | `ease_out` | Kreislinie, Radius 5 → 13, Deckkraft 0,6 → 0 |
| A7 | Takt-Punkt: Ring atmet | Klicker läuft mit Intervall unter 334 ms, Makro läuft | Schleife 1,6 s | `sine` | Kreislinie Radius 9, Deckkraft 0,25 ↔ 0,6 |
| A8 | Aufnahme-Punkt blinkt weich | Zustand Nimmt auf | Schleife 1,2 s | `sine` | Deckkraft 1 ↔ 0,35 |
| A9 | Vorlauf: Zahl wechselt, Ring läuft ab | jede volle Sekunde bzw. laufend | Zahl 200 ms, Ring über die ganze Vorlaufzeit | Zahl `ease_out`, Ring `linear` | Zahl: Deckkraft 0 → 1, y-Versatz 4 → 0. Ring: Bogen aus 48 Segmenten, 2 px, `amber`, Rest aus `starts_at`. |
| A10 | Fortschrittslinie im Statuskopf | Wertänderung | 100 ms nachgeführt | `linear` | `animate_value_with_time` auf den Anteil |
| A11 | Markierung der laufenden Aktion | `Status::action` wechselt | 150 ms ein und aus | `ease_out` | je Zeile `animate_bool_with_time_and_easing` auf die Deckkraft von Fläche und Strich. Bei schnellen Makros entsteht so eine kurze Spur. |
| A12 | Fortschritt in der Zeile bei Warten und Mausbewegung | laufend | Echtzeit | `linear` | Breite = verstrichen durch `action_duration` |
| A13 | Ansicht folgt der laufenden Zeile | laufende Zeile verlässt den sichtbaren Bereich abzüglich zweier Zeilen Rand | 200 bis 300 ms | egui-Standard | `response.scroll_to_me(Some(Align::Center))`, `style.scroll_animation` |
| A14 | Schieber im Segmentschalter gleitet | Auswahl | 150 ms | `ease_out` | eigener Tween für x und Breite |
| A15 | Daumen des Schalters fährt, Spur färbt sich | Umschalten | 120 ms | `ease_out` | `animate_bool_with_time_and_easing` |
| A16 | Neue Zeile blendet ein und blitzt in der Akzentfarbe auf | Hinzufügen, Duplizieren, Aufnahme, gewählte Position | 150 ms ein, Blitz 600 ms | `linear`, Blitz `ease_out` | Deckkraft 0 → 1, `accent_tint` mit Deckkraft 1 → 0 |
| A17 | Parameter klappen auf und zu | Zeile aufklappen | 160 ms | `ease_out` | `animate_bool_with_time_and_easing` auf die Höhe, Inhalt beschnitten |
| A18 | Toast, Menü, Popover erscheinen und gehen | Anzeigen, Schließen | 180 ms ein, 140 ms aus | `ease_out`, `ease_in` | Deckkraft, beim Toast zusätzlich y-Versatz 8 → 0 |
| A19 | Rahmen des Tastenfelds pulsiert | Zuhören | Schleife 1,2 s | `sine` | Deckkraft des Rahmens 0,5 ↔ 1 |
| A20 | Fehler- oder Warntext am Feld erscheint | Prüfung schlägt an | 120 ms | `linear` | Deckkraft 0 → 1 |
| A21 | Gezogene Zeile schwebt | Ziehen am Griff | sofort | | Zeile folgt dem Zeiger mit `shadow_2` und Deckkraft 0,9, Einfügelinie 2 px `accent`. Andere Zeilen rücken ohne Animation. |

Bewusst ohne Animation: Zähler (ändert sich zu oft), Löschen einer Zeile (das Rückgängig steht im
Toast), Hover, Designwechsel, Sprachwechsel.

---

## 14. Texte DE/EN

Platzhalter in geschweiften Klammern. Mehrzahlformen als zwei Schlüssel (`_one`, `_other`).
Anführungszeichen: Deutsch „…“, Englisch “…”.

### 14.1 Navigation, Statuskopf, Statuszeile

| Schlüssel | Deutsch | Englisch |
|---|---|---|
| `app.title` | Universal Autoclicker | Universal Autoclicker |
| `app.title_state` | {state} – Universal Autoclicker | {state} – Universal Autoclicker |
| `nav.clicker` | Klicker | Clicker |
| `nav.macros` | Makros | Macros |
| `nav.settings` | Einstellungen | Settings |
| `state.idle` | Bereit | Ready |
| `state.countdown` | Startet in {n} s | Starting in {n} s |
| `state.countdown_title` | Startet | Starting |
| `state.running` | Läuft | Running |
| `state.recording` | Nimmt auf | Recording |
| `state.picking` | Position wählen | Pick a position |
| `state.paused` | Pausiert | Paused |
| `btn.start` | Starten | Start |
| `btn.stop` | Stoppen | Stop |
| `btn.finish` | Beenden | Finish |
| `btn.cancel` | Abbrechen | Cancel |
| `btn.resume` | Fortsetzen | Resume |
| `btn.pause` | Pausieren | Pause |
| `head.countdown_hint` | bricht ab | cancels |
| `head.clicks_one` | Klick | click |
| `head.clicks_other` | Klicks | clicks |
| `head.keys_one` | Tastendruck | key press |
| `head.keys_other` | Tastendrücke | key presses |
| `head.of_limit` | von {max} | of {max} |
| `head.time_left` | noch {time} | {time} left |
| `head.action_progress` | Aktion {i} von {n} | Action {i} of {n} |
| `head.action_progress_short` | Aktion {i}/{n} | Action {i}/{n} |
| `head.run_progress` | Durchlauf {i} von {n} | Run {i} of {n} |
| `head.run_progress_short` | Durchlauf {i}/{n} | Run {i}/{n} |
| `head.run_endless` | Durchlauf {i} | Run {i} |
| `head.recorded_one` | Aktion | action |
| `head.recorded_other` | Aktionen | actions |
| `head.pick_hint` | Klicke auf die Zielstelle | Click the target spot |
| `head.no_macro` | Kein Makro ausgewählt | No macro selected |
| `sum.click` | {what} alle {interval} {where} | {what} every {interval} {where} |
| `sum.key` | Taste {key} alle {interval} | Key {key} every {interval} |
| `sum.key_double` | Taste {key} doppelt alle {interval} | Key {key} twice every {interval} |
| `sum.macro_one` | Makro „{name}“, 1 Aktion | Macro “{name}”, 1 action |
| `sum.macro_other` | Makro „{name}“, {n} Aktionen | Macro “{name}”, {n} actions |
| `sum.at_pointer` | am Mauszeiger | at the pointer |
| `sum.at_fixed_one` | an 1 festen Position | at 1 fixed position |
| `sum.at_fixed_other` | an {n} festen Positionen | at {n} fixed positions |
| `click.left` | Linksklick | Left click |
| `click.right` | Rechtsklick | Right click |
| `click.middle` | Mittelklick | Middle click |
| `click.x1` | Klick mit Seitentaste 1 | Side button 1 click |
| `click.x2` | Klick mit Seitentaste 2 | Side button 2 click |
| `dblclick.left` | Doppelklick links | Left double click |
| `dblclick.right` | Doppelklick rechts | Right double click |
| `dblclick.middle` | Doppelklick Mitte | Middle double click |
| `dblclick.x1` | Doppelklick mit Seitentaste 1 | Side button 1 double click |
| `dblclick.x2` | Doppelklick mit Seitentaste 2 | Side button 2 double click |
| `sl.toggle` | Start/Stopp | Start/stop |
| `sl.record` | Aufnahme | Record |
| `sl.estop` | Not-Stopp | Emergency stop |
| `sl.stop` | Stoppen | Stop |
| `sl.finish` | Beenden | Finish |
| `sl.cancel` | Abbrechen | Cancel |
| `sl.pick_more` | + Klick weitere Position | + click adds another position |
| `sl.hotkeys_inactive_one` | 1 Hotkey nicht aktiv | 1 hotkey not active |
| `sl.hotkeys_inactive_other` | {n} Hotkeys nicht aktiv | {n} hotkeys not active |
| `lock.running` | Während des Laufs gesperrt. | Locked while running. |
| `lock.recording` | Während der Aufnahme gesperrt. | Locked while recording. |

### 14.2 Klicker

| Schlüssel | Deutsch | Englisch |
|---|---|---|
| `clicker.profile` | Profil | Profile |
| `profile.default` | Standard | Default |
| `profile.new_name` | Profil {n} | Profile {n} |
| `profile.copy_name` | {name} (Kopie) | {name} (copy) |
| `profile.menu_tooltip` | Profil verwalten | Manage profile |
| `profile.new` | Neues Profil | New profile |
| `profile.duplicate` | Duplizieren | Duplicate |
| `profile.rename` | Umbenennen | Rename |
| `profile.reset` | Auf Standardwerte zurücksetzen | Reset to defaults |
| `profile.delete` | Profil löschen | Delete profile |
| `toast.profile_deleted` | Profil „{name}“ gelöscht | Profile “{name}” deleted |
| `toast.profile_reset` | Profil zurückgesetzt | Profile reset |
| `sec.action` | Aktion | Action |
| `f.input` | Eingabe | Input |
| `opt.mouse` | Maus | Mouse |
| `opt.keyboard` | Tastatur | Keyboard |
| `f.mouse_button` | Maustaste | Mouse button |
| `mb.left` | Links | Left |
| `mb.right` | Rechts | Right |
| `mb.middle` | Mitte | Middle |
| `mb.x1` | Seitentaste 1 (Zurück) | Side button 1 (Back) |
| `mb.x2` | Seitentaste 2 (Vor) | Side button 2 (Forward) |
| `f.key` | Taste | Key |
| `key.placeholder` | Taste drücken … | Press a key … |
| `f.click_type` | Klickart | Click type |
| `opt.single` | Einfach | Single |
| `opt.double` | Doppelt | Double |
| `sec.interval` | Intervall | Interval |
| `f.every` | Alle | Every |
| `unit.ms` | ms | ms |
| `unit.s` | s | s |
| `unit.min` | min | min |
| `unit.h` | h | h |
| `rate.per_second` | {n} pro Sekunde | {n} per second |
| `rate.per_minute` | {n} pro Minute | {n} per minute |
| `f.random` | Zufall | Random |
| `random.range` | {min}–{max} ms | {min}–{max} ms |
| `interval.fast_hint` | Unter 10 ms reagieren manche Programme nicht mehr zuverlässig. | Below 10 ms some programs stop responding reliably. |
| `sec.position` | Position | Position |
| `f.where` | Ort | Where |
| `opt.pointer` | Mauszeiger | Pointer |
| `opt.fixed_positions` | Feste Positionen | Fixed positions |
| `pos.pick` | Position wählen | Pick position |
| `pos.remove` | Position entfernen | Remove position |
| `pos.empty_title` | Noch keine Position | No position yet |
| `pos.empty_body` | Wähle eine Stelle am Bildschirm aus. | Pick a spot on the screen. |
| `pos.order_hint` | Pro Intervall wird die nächste Position angeklickt, danach wieder die erste. | Each interval clicks the next position, then starts over. |
| `pos.offscreen` | Liegt außerhalb aller Bildschirme. | Outside all screens. |
| `toast.position_removed` | Position entfernt | Position removed |
| `sec.start_end` | Start und Ende | Start and end |
| `f.start_delay` | Vorlauf | Start delay |
| `f.stop` | Stoppen | Stop |
| `opt.manual` | Manuell | Manually |
| `opt.count` | Anzahl | Count |
| `opt.duration` | Dauer | Duration |
| `toast.done_clicks` | Fertig: {n} Klicks in {time}. | Done: {n} clicks in {time}. |
| `toast.done_keys` | Fertig: {n} Tastendrücke in {time}. | Done: {n} key presses in {time}. |
| `toast.busy` | Es läuft bereits: {what}. | Already running: {what}. |
| `busy.clicker` | Klicker | Clicker |
| `busy.macro` | Makro „{name}“ | Macro “{name}” |
| `busy.recording` | Aufnahme | Recording |

### 14.3 Makros und Editor

| Schlüssel | Deutsch | Englisch |
|---|---|---|
| `macros.new` | Neues Makro | New macro |
| `macros.record` | Aufnehmen | Record |
| `macros.empty_title` | Noch keine Makros | No macros yet |
| `macros.empty_body` | Nimm deine Eingaben auf oder stelle ein Makro aus einzelnen Aktionen zusammen. | Record your input or build a macro from single actions. |
| `macros.empty_record` | Aufnahme starten | Start recording |
| `macros.empty_new` | Leeres Makro erstellen | Create empty macro |
| `macro.new_name` | Makro {n} | Macro {n} |
| `macro.recorded_name` | Aufnahme {date} {time} | Recording {date} {time} |
| `macro.copy_name` | {name} (Kopie) | {name} (copy) |
| `macro.meta_none` | Keine Aktionen | No actions |
| `macro.meta_one` | 1 Aktion, {duration} | 1 action, {duration} |
| `macro.meta_other` | {n} Aktionen, {duration} | {n} actions, {duration} |
| `macro.no_hotkey` | Kein Hotkey | No hotkey |
| `macro.run` | Makro starten | Run macro |
| `macro.stop` | Makro stoppen | Stop macro |
| `macro.more` | Weitere Befehle | More commands |
| `macro.open` | Öffnen | Open |
| `macro.rename` | Umbenennen | Rename |
| `macro.duplicate` | Duplizieren | Duplicate |
| `macro.delete` | Makro löschen | Delete macro |
| `toast.macro_deleted` | Makro „{name}“ gelöscht | Macro “{name}” deleted |
| `toast.undo` | Rückgängig | Undo |
| `editor.back` | Makros | Macros |
| `editor.name_tooltip` | Umbenennen | Rename |
| `f.hotkey` | Hotkey | Hotkey |
| `hotkey.placeholder` | Hotkey festlegen | Set hotkey |
| `hotkey.listening` | Tastenkombination drücken … | Press a key combination … |
| `hotkey.clear` | Hotkey entfernen | Remove hotkey |
| `key.clear` | Taste entfernen | Remove key |
| `f.repeat` | Wiederholungen | Repetitions |
| `opt.endless` | Endlos | Endless |
| `f.speed` | Tempo | Speed |
| `editor.add` | Aktion | Action |
| `editor.add_tooltip` | Aktion hinzufügen | Add action |
| `editor.count_none` | Keine Aktionen | No actions |
| `editor.count_one` | 1 Aktion | 1 action |
| `editor.count_other` | {n} Aktionen | {n} actions |
| `editor.empty_title` | Dieses Makro ist leer | This macro is empty |
| `editor.empty_body` | Füge eine Aktion hinzu oder nimm deine Eingaben auf. | Add an action or record your input. |
| `editor.follow` | Zur aktiven Aktion | Go to active action |
| `act.click` | Mausklick | Mouse click |
| `act.move` | Mausbewegung | Mouse move |
| `act.scroll` | Scrollen | Scroll |
| `act.key` | Taste | Key |
| `act.text` | Text eingeben | Type text |
| `act.wait` | Warten | Wait |
| `row.down.left` | Linke Maustaste drücken | Press left button |
| `row.up.left` | Linke Maustaste loslassen | Release left button |
| `row.down.right` | Rechte Maustaste drücken | Press right button |
| `row.up.right` | Rechte Maustaste loslassen | Release right button |
| `row.down.middle` | Mittlere Maustaste drücken | Press middle button |
| `row.up.middle` | Mittlere Maustaste loslassen | Release middle button |
| `row.down.x` | Seitentaste {n} drücken | Press side button {n} |
| `row.up.x` | Seitentaste {n} loslassen | Release side button {n} |
| `row.key_tap` | Taste | Key |
| `row.key_double` | Taste doppelt | Key twice |
| `row.key_down` | Taste drücken | Key down |
| `row.key_up` | Taste loslassen | Key up |
| `row.at_pointer` | am Mauszeiger | at the pointer |
| `row.move_value` | X {x}  Y {y}, {duration} | X {x}  Y {y}, {duration} |
| `row.group_value` | {n} Punkte, {duration} | {n} points, {duration} |
| `row.scroll_up` | {n} Rasten hoch | {n} notches up |
| `row.scroll_down` | {n} Rasten runter | {n} notches down |
| `row.scroll_left` | {n} Rasten links | {n} notches left |
| `row.scroll_right` | {n} Rasten rechts | {n} notches right |
| `row.wait_random` | {duration} ± {ms} | {duration} ± {ms} |
| `p.button` | Maustaste | Mouse button |
| `p.mode` | Art | Mode |
| `p.mode_single` | Einfach | Single |
| `p.mode_double` | Doppelt | Double |
| `p.mode_down` | Drücken | Press |
| `p.mode_up` | Loslassen | Release |
| `p.mode_tap` | Tippen | Tap |
| `p.mode_double_tap` | Doppelt tippen | Double tap |
| `p.where` | Ort | Where |
| `p.fixed_position` | Feste Position | Fixed position |
| `p.pick` | Wählen | Pick |
| `p.target` | Ziel | Target |
| `p.duration` | Dauer | Duration |
| `p.direction` | Richtung | Direction |
| `p.dir_up` | Hoch | Up |
| `p.dir_down` | Runter | Down |
| `p.dir_left` | Links | Left |
| `p.dir_right` | Rechts | Right |
| `p.notches` | Rasten | Notches |
| `p.key` | Taste | Key |
| `p.text` | Text | Text |
| `p.random` | Zufall | Random |
| `row.duplicate` | Duplizieren | Duplicate |
| `row.delete` | Löschen | Delete |
| `row.enable` | Aktivieren | Enable |
| `row.disable` | Deaktivieren | Disable |
| `row.move_up` | Nach oben | Move up |
| `row.move_down` | Nach unten | Move down |
| `row.expand_group` | Einzelne Bewegungen anzeigen | Show single moves |
| `toast.action_deleted_one` | Aktion gelöscht | Action deleted |
| `toast.action_deleted_other` | {n} Aktionen gelöscht | {n} actions deleted |
| `toast.recorded_one` | 1 Aktion aufgenommen | 1 action recorded |
| `toast.recorded_other` | {n} Aktionen aufgenommen | {n} actions recorded |
| `toast.recorded_none` | Nichts aufgenommen | Nothing recorded |
| `err.no_key` | Keine Taste gewählt | No key selected |
| `err.no_text` | Kein Text eingegeben | No text entered |
| `err.offscreen` | Position außerhalb aller Bildschirme | Position outside all screens |

### 14.4 Hinweise und Fehler

| Schlüssel | Deutsch | Englisch |
|---|---|---|
| `alert.estop` | Der Not-Stopp-Hotkey ist nicht aktiv. Ohne ihn lässt sich ein Lauf nicht sicher abbrechen. | The emergency stop hotkey is not active. Without it a run cannot be stopped safely. |
| `alert.estop_action` | Hotkeys öffnen | Open hotkeys |
| `alert.no_positions` | Lege mindestens eine feste Position fest. | Add at least one fixed position. |
| `alert.no_key` | Wähle die Taste, die gedrückt werden soll. | Choose the key to press. |
| `alert.no_key_action` | Taste wählen | Choose key |
| `alert.macro_empty` | Das Makro enthält keine aktiven Aktionen. | The macro has no enabled actions. |
| `alert.incomplete_one` | 1 Aktion ist unvollständig. | 1 action is incomplete. |
| `alert.incomplete_other` | {n} Aktionen sind unvollständig. | {n} actions are incomplete. |
| `alert.incomplete_action` | Erste anzeigen | Show first |
| `alert.load_failed` | Die Einstellungen konnten nicht gelesen werden. Die alte Datei wurde gesichert, es gelten die Standardwerte. | The settings could not be read. The old file was backed up and defaults are in use. |
| `alert.open_folder` | Datenordner öffnen | Open data folder |
| `alert.save_failed` | Änderungen konnten nicht gespeichert werden. Prüfe, ob der Datenordner beschreibbar ist. | Changes could not be saved. Check that the data folder is writable. |
| `alert.retry` | Erneut versuchen | Try again |
| `alert.close` | Hinweis schließen | Dismiss |
| `toast.hooks_failed` | Die Eingabe-Erfassung ließ sich nicht starten. | Input capture could not be started. |
| `hk.err_reserved` | {combo} ist für Windows reserviert. | {combo} is reserved by Windows. |
| `hk.err_modifier` | Buchstaben, Ziffern und Leertaste brauchen Strg oder Alt dazu. | Letters, digits and Space need Ctrl or Alt. |
| `hk.err_taken` | Schon vergeben an „{owner}“. | Already used by “{owner}”. |
| `hk.take_over` | Hier verwenden | Use here |
| `hk.err_self` | Diese Taste drückt der Klicker selbst. | The clicker presses this key itself. |
| `hk.err_os` | {combo} ist von einem anderen Programm belegt. Wähle eine andere Kombination. | {combo} is taken by another program. Choose another combination. |
| `hk.warn_altgr` | Strg+Alt entspricht AltGr und kann beim Tippen Zeichen auslösen. | Ctrl+Alt equals AltGr and can produce characters while typing. |
| `hk.warn_common` | {combo} ist in vielen Programmen belegt und funktioniert dort dann nicht mehr. | {combo} is used by many programs and will stop working there. |
| `hk.owner_macro` | Makro „{name}“ | Macro “{name}” |

### 14.5 Einstellungen

| Schlüssel | Deutsch | Englisch |
|---|---|---|
| `set.title` | Einstellungen | Settings |
| `set.sec_hotkeys` | Globale Hotkeys | Global hotkeys |
| `hk.toggle` | Klicker starten/stoppen | Start/stop clicker |
| `hk.record` | Aufnahme starten/beenden | Start/finish recording |
| `hk.estop` | Not-Stopp | Emergency stop |
| `hk.pause` | Pausieren/fortsetzen | Pause/resume |
| `hk.estop_hint` | Stoppt sofort alles: Klicker, Makro, Aufnahme und Vorlauf. | Stops everything at once: clicker, macro, recording and start delay. |
| `hk.restore` | Standard-Hotkeys wiederherstellen | Restore default hotkeys |
| `toast.hotkeys_restored` | Standard-Hotkeys wiederhergestellt | Default hotkeys restored |
| `set.sec_recording` | Aufnahme | Recording |
| `set.record_path` | Mausbewegung aufnehmen | Record mouse movement |
| `set.record_path_hint` | Zeichnet den ganzen Weg des Mauszeigers auf. | Records the full path of the pointer. |
| `set.sec_window` | Fenster | Window |
| `set.close_to_tray` | Schließen minimiert in den Infobereich | Closing minimizes to the notification area |
| `set.sec_appearance` | Darstellung | Appearance |
| `set.language` | Sprache | Language |
| `set.lang_system` | System | System |
| `set.lang_de` | Deutsch | Deutsch |
| `set.lang_en` | English | English |
| `set.theme` | Design | Theme |
| `set.theme_system` | System | System |
| `set.theme_light` | Hell | Light |
| `set.theme_dark` | Dunkel | Dark |
| `set.motion` | Animationen | Animations |
| `set.motion_system` | System | System |
| `set.motion_on` | An | On |
| `set.motion_reduced` | Reduziert | Reduced |
| `set.sec_about` | Über | About |
| `about.version` | Universal Autoclicker {version} | Universal Autoclicker {version} |
| `about.licenses` | Lizenzen anzeigen | Show licenses |
| `about.licenses_title` | Lizenzen | Licenses |
| `about.data_folder` | Datenordner öffnen | Open data folder |

### 14.6 Tray und Benachrichtigungen

| Schlüssel | Deutsch | Englisch |
|---|---|---|
| `tray.tip_idle` | Universal Autoclicker – Bereit | Universal Autoclicker – Ready |
| `tray.tip_clicker` | Universal Autoclicker – Klicker läuft | Universal Autoclicker – Clicker running |
| `tray.tip_macro` | Universal Autoclicker – Makro „{name}“ läuft | Universal Autoclicker – Macro “{name}” running |
| `tray.tip_recording` | Universal Autoclicker – Aufnahme läuft | Universal Autoclicker – Recording |
| `tray.tip_warn` | Universal Autoclicker – Not-Stopp nicht aktiv | Universal Autoclicker – Emergency stop not active |
| `tray.open` | Fenster öffnen | Open window |
| `tray.clicker_start` | Klicker starten | Start clicker |
| `tray.clicker_stop` | Klicker stoppen | Stop clicker |
| `tray.record_start` | Aufnahme starten | Start recording |
| `tray.record_stop` | Aufnahme beenden | Finish recording |
| `tray.macro_run` | Makro starten | Run macro |
| `tray.macro_stop` | Makro stoppen | Stop macro |
| `tray.macros_none` | Keine Makros vorhanden | No macros |
| `tray.macros_all` | Alle Makros anzeigen | Show all macros |
| `tray.profile` | Profil | Profile |
| `tray.stop_all` | Alles stoppen | Stop everything |
| `tray.settings` | Einstellungen | Settings |
| `tray.quit` | Beenden | Quit |
| `note.tray_title` | Universal Autoclicker läuft weiter | Universal Autoclicker keeps running |
| `note.tray_body` | Die Hotkeys bleiben aktiv. Beenden kannst du über das Symbol im Infobereich. | Hotkeys stay active. Quit from the icon in the notification area. |
| `note.hotkey_title` | Hotkey nicht aktiv | Hotkey not active |
| `note.hotkey_body` | {combo} ist von einem anderen Programm belegt. | {combo} is taken by another program. |
| `note.blocked_title` | Start nicht möglich | Cannot start |

Der Text von `note.blocked_title` wird mit dem passenden `alert.*`-Satz als Inhalt gezeigt.

---

## 15. Hinweise zur Umsetzung in egui

Aufbau

- `TopBottomPanel::top` für Navigation, ein zweites für den Statuskopf, `TopBottomPanel::bottom` für
  die Statuszeile, `CentralPanel` mit einem `ScrollArea::vertical` für die Ansicht. Rahmen und
  Innenabstände der Panels auf 0 setzen und selbst zeichnen.
- Toast und „Zur aktiven Aktion“ liegen in einer `egui::Area` über der Ansicht.

Stil

- `ctx.set_visuals_of(Theme::Dark, ..)` und `ctx.set_visuals_of(Theme::Light, ..)` aus den Tokens
  füllen. `ctx.set_theme(ThemePreference::System | Dark | Light)` schaltet um. Bei fester Wahl
  zusätzlich `ViewportCommand::SetTheme(..)`, damit die native Titelleiste mitzieht.
- Zuordnung: `panel_fill` = `bg`, `window_fill` = `overlay`, `extreme_bg_color` = `input_bg`,
  `selection.bg_fill` = `accent_tint`, `widgets.*.corner_radius` = `radius_m`,
  `window_corner_radius` und `menu_corner_radius` = `radius_l`, `popup_shadow` = `shadow_1`.
- `spacing.item_spacing` = (8, 8), `spacing.interact_size` = (28, 28), `spacing.button_padding` =
  (12, 4), Scrollleiste schwebend und 8 breit.
- Die Feldnamen von `Visuals` und `Spacing` gegen egui 0.38 prüfen, sie wurden zwischen Versionen
  umbenannt (zum Beispiel `rounding` zu `corner_radius`).
- `style.animation_time` = 0,12. Bei „Reduziert“ 0.

Eigene Widgets (jeweils eine Funktion oder ein `Widget`, alle lesen nur Tokens):
`nav_tabs`, `transport_head`, `transport_button`, `pulse_dot`, `countdown_ring`, `status_line`,
`segmented`, `switch`, `keycap`, `key_field`, `number_field` mit Einheit, `form_row`, `action_row`,
`move_group_row`, `macro_row`, `position_row`, `alert_bar`, `toast`, `empty_state`.

Animationen

- Für boolesche Zustände `ctx.animate_bool_with_time_and_easing(id, value, time, easing)`.
- `animate_value_with_time` ist linear. Für A1, A3, A4, A14 einen kleinen eigenen Tween anlegen:
  Startwert, Zielwert, Startzeit aus `ctx.input(|i| i.time)`, Easing. Solange er läuft,
  `ctx.request_repaint()` aufrufen.
- Die Engine ruft ihren `notify`-Callback bei jeder Statusänderung. Dort `ctx.request_repaint()`
  aufrufen, aber höchstens alle 33 ms (Zeitstempel in einem `AtomicU64`). Bei 1 ms Intervall würde
  die UI sonst tausendmal pro Sekunde zeichnen.
- Die UI liest `engine.status()` einmal je Bild und leitet daraus Zustand, Zähler und aktive Zeile ab.

Fenster und Tray

- Verbergen mit `ViewportCommand::Visible(false)`, Zeigen mit `Visible(true)` und `Focus`.
- Schließen abfangen: bei `close_requested` und aktivem „Schließen minimiert“ `CancelClose` senden
  und verbergen.
- Tray-, Menü- und Hotkey-Ereignisse nicht in `App::update` abholen. Bei verborgenem Fenster ruft
  eframe unter Windows `update` nicht zuverlässig auf. Die Ereignisse in einem eigenen Thread bzw.
  über die Handler der Crates entgegennehmen, dort die Engine steuern und das Fenster über das
  Fensterhandle zeigen. Siehe Abschnitt 18.
- Sprache: `sys-locale` (bereits in `Cargo.toml`) für „System“.
- Windows-Einstellung für Animationen: `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)`.
- Hellen oder dunklen Systemmodus für das Tray-Icon:
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\SystemUsesLightTheme`.

Barrierefreiheit

- Jedes Element ist per Tab erreichbar und zeigt den Fokusring.
- Symbolknöpfe haben einen Tooltip und denselben Text als Namen für AccessKit.
- Zustandswechsel des Statuskopfs werden als Text ausgegeben, nicht nur als Farbe.
- Zu prüfen vor Abnahme: beide Designs, beide Sprachen, 420 und 480 px Breite, 100 und 150 % DPI.

---

## 16. Benötigte Erweiterungen am Kern

Die UI kommt mit dem vorhandenen Modell fast aus. Es fehlen:

| Erweiterung | Zweck | Version |
|---|---|---|
| `Settings.motion: System, On, Reduced` | Einstellung Animationen | 0.1 |
| `Settings.tray_hint_shown: bool` | einmalige Benachrichtigung beim ersten Verbergen | 0.1 |
| `Hotkeys::default().stop` auf `control+alt+Escape` | empfohlener Standard, siehe 12.1 | 0.1 |
| Registrierungsergebnis je Hotkey (aktiv oder abgelehnt) im UI-Zustand | Konfliktanzeige nach 9.6, Fall 5 | 0.1, liegt in der UI-Schicht |
| Abfrage der Bildschirmgrenzen (virtueller Desktop) | Prüfung „außerhalb aller Bildschirme“ | 0.1 |
| `Mode::CaptureKey`: nur Esc ohne Zusatztaste bricht ab, Esc mit Zusatztasten wird als Kombination gemeldet | sonst lässt sich Strg+Alt+Esc nicht neu erfassen | 0.1 |
| Pause und Fortsetzen in `Engine`, `Hotkeys.pause` | Zustand Pausiert | 0.2 |
| `Settings.always_on_top`, Autostart | weitere Fensteroptionen | später |

Nicht nötig: eine eigene Aktionsart für Mauspfade (Gruppierung in der Anzeige), ein Feld für die
Einheit des Intervalls (wird abgeleitet), ein Rückgängig-Verlauf im Modell (liegt im UI-Zustand).

---

## 17. Priorisierung

**Version 0.1.0, muss**

- Fensterrahmen: Navigation, Statuskopf mit allen Zuständen außer Pausiert, Statuszeile.
- Klicker vollständig: Maus (fünf Tasten, einfach und doppelt), Tastaturtaste, Intervall mit
  Einheit, Zufall, Mauszeiger oder mehrere feste Positionen, Position wählen, Vorlauf, Stoppen nach
  Anzahl oder Dauer, Zähler, Fortschrittslinie, Markierung der aktiven Position.
- Profile: wählen, neu, duplizieren, umbenennen, zurücksetzen, löschen. Sofortiges Speichern.
- Makros: Liste, Editor mit sechs Aktionsarten, hinzufügen, löschen, duplizieren, umsortieren (Griff
  und Alt+Pfeil), Parameter, deaktivieren, Wiederholungen, Tempo, Mehrfachauswahl, Rückgängig.
- Lauf: Markierung der laufenden Aktion, Fortschritt in Warte- und Bewegungszeilen, Folgen mit
  „Zur aktiven Aktion“.
- Aufnahme mit Live-Liste, Option Mausbewegung, Bewegungsgruppen.
- Hotkeys: drei globale, je Makro einer, Tastenfeld, alle Prüfungen aus 9.6, Start nur mit aktivem
  Not-Stopp.
- Tray: Icon mit Zuständen, Menü, Schließen in den Infobereich, einmaliger Hinweis, zweite Instanz.
- Deutsch und Englisch, Design hell, dunkel und System.
- Leere Zustände, Hinweisbalken, Toast mit Rückgängig.
- Animationen A1, A2, A4 bis A12, A13, A15, A16, A18, A19, A20. Einstellung „Reduziert“.

**Version 0.1.0, wenn Zeit bleibt**

- A3 (Editor gleitet), A14 (Schieber gleitet), A17 (Aufklappen animiert), A21 mit Schatten.
- Umschalt+Klick bei der Positionswahl.
- Windows-Benachrichtigungen bei verborgenem Fenster (ohne sie bleibt das Tray-Icon als Signal).

**Später**

- Pausieren und Fortsetzen (Engine, Hotkey F7, Zustand Pausiert, Nebenknopf im Statuskopf).
- Pick-Overlay über alle Bildschirme mit Fadenkreuz, Lupe, Markierung vorhandener Positionen,
  Feinjustierung mit Pfeiltasten.
- Schutzzone: Der Klicker hält an, solange der Mauszeiger über dem eigenen Fenster ist.
- Zweispaltiger Makro-Editor ab 820 px Fensterbreite (Liste links, Editor rechts).
- Aktionen kopieren und einfügen, Wartezeiten gesammelt ändern oder entfernen.
- Weitere Aktionsarten: Schleife, auf Pixelfarbe warten, Fenster aktivieren, Kommentar, relative
  Mausbewegung, Verzögerung je Zeichen bei Text.
- Makros und Profile importieren und exportieren.
- Kleine Anzeige am Bildschirmrand, wenn das Fenster verborgen ist. Tonsignal bei Start und Stopp.
- Immer im Vordergrund, Mit Windows starten, Minimiert starten.
- Fortschritt im Taskleistensymbol, Windows-Akzentfarbe, Hochkontrast-Design.
- Hotkeys je Profil, Positionen relativ zu einem Fenster.

---

## 18. Offene Punkte und Risiken

Entscheidungen, die hier getroffen wurden und die der Auftraggeber bestätigen sollte

1. **Profile** enthalten nur die Klicker-Einstellung. Hotkeys und Makros gelten für alle Profile.
2. **Scrollen** wird immer mit aufgenommen, obwohl die Vorgabe nur Klicks und Tasten nennt. Der Kern
   tut das bereits. Ohne Scrollen wären die meisten Aufnahmen nicht abspielbar.
3. **Schließen** verbirgt das Fenster in den Infobereich (Standard an, wie im Modell).
4. **Not-Stopp** auf Strg+Alt+Esc statt Strg+Umschalt+F12.
5. **Schrift** IBM Plex statt Segoe UI. Der Wechsel wäre eine Zeile in der Schrifteinrichtung, die
   Breitenrechnung bliebe gültig, weil Segoe UI schmaler läuft.
6. **Vorlauf** gilt auch beim Start per Hotkey, weil er im Profil steht (`start_delay_ms`).
7. **Keine Pause** in 0.1. Seit 0.2 vorhanden, ebenso Mehrfachauswahl, Pick-Overlay und der
   Hinweis beim ersten Verbergen. Während des Overlays ist das Fenster verborgen. Seit 0.3 ist der Klicker ohne
   Expertenmodus ein kompaktes Formular, an dessen Höhe sich das Fenster anpasst.

Technische Risiken, jeweils früh mit einem kleinen Versuch klären

1. **Verborgenes Fenster.** Ob `update` bei `Visible(false)` läuft, entscheidet, wie Tray und
   Hotkeys angebunden werden. Der Entwurf geht vom ungünstigen Fall aus (eigener Thread).
2. **Selbstauslösung von Hotkeys.** `global-hotkey` nutzt `RegisterHotKey`. Von der Engine erzeugte
   Tastendrücke können registrierte Hotkeys auslösen. Prüfung 4 in 9.6 deckt den Klicker ab. Für
   Makros beim Start prüfen, ob eine Tastenaktion einem Hotkey der App entspricht, und das wie eine
   unvollständige Aktion behandeln (Fehlertext „Diese Taste ist ein Hotkey der App“ ergänzen).
3. **Programme mit Administratorrechten.** Windows verwirft Eingaben an höher berechtigte Fenster
   ohne Fehlermeldung. Die UI kann das nicht erkennen. Ein Hinweis in der Hilfe oder ein Start als
   Administrator ist später zu entscheiden.
4. **Phosphor-Namen und Schnitte** gegen `egui-phosphor` 0.15 prüfen.
5. **Zuhören im Tastenfeld.** Abmelden und erneutes Anmelden aller Hotkeys muss auch dann sauber
   laufen, wenn das Fenster währenddessen den Fokus verliert (dann Zuhören beenden).
6. **Gemischte DPI.** Koordinaten sind physische Pixel des virtuellen Desktops und können negativ
   sein. Die Zahlenfelder müssen negative Werte annehmen.

Quellen der Recherche: Microsoft-Dokumentation zu `RegisterHotKey` (F12 reserviert, Windows-Taste
dem System vorbehalten), docs.rs zu egui 0.38 (`Context::animate_*`, `ViewportBuilder`), docs.rs zu
`egui-phosphor` 0.15, Übersichten zu OP Auto Clicker, GS Auto Clicker und TinyTask (F6 als übliche
Starttaste, zwei Klickorte), Dokumentation von Macro Recorder und Keyboard Maestro (Aktionsliste mit
Bearbeiten in der Zeile).
