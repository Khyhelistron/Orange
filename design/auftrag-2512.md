# Orange, 25. Dezember: wer baut was

Drei Leute bauen gleichzeitig im selben Ordner. Jede Datei hat genau einen Besitzer. Eine fremde Datei wird nicht angefasst, auch nicht „nur kurz“; fehlt dort etwas, steht es im Bericht.

| Wer | Dateien |
| --- | --- |
| **Kern** (Rust) | `app/src-tauri/**`, `test/adb.py`, `test/attrappen/**`, `design/texte-neu-kern.json` |
| **Bewegung** | `app/src/Match.tsx`, `Mini.tsx`, `Party.tsx`, `Logo.tsx`, `slice.ts`, `Head.tsx`, `animata/text/ticker.tsx`, `design/texte-neu-bewegung.json`; in `main.tsx` nur der Seitenwechsel (`MOVES`, `inMatch`), in `store.ts` nur die Funktion `connect()`, in `style.css` nur ein eigener Abschnitt am Ende |
| **Seiten** (Hauptsitzung) | alles andere in `app/src`, dazu `design/texte-neu.json` |

## Der Ton des Besitzers

- Das jetzige Aussehen gefällt („sieht clean aus“, „sehr schön“). Es wird erweitert, nicht umgebaut.
- Keine Seitenleisten, nichts Enges, keine Handkarten im laufenden Match, kein 3D, kein Elixier des Gegners. Die Scheibe nur als Logo und Symbol.
- Nichts zeigen, wofür es keine echten Daten gibt.
- **Jeder Satz muss nötig sein.** Wörtlich: „bei überall, wo du irgendwas hingeschrieben hast, musst du dir denken, ist das wirklich nötig, um die Funktion zu erklären.“ Erst prüfen, ob es ohne Text geht. Kein Hinweis, der nur die Überschrift wiederholt.
- Texte auf Deutsch in der Du-Form, einfache Wörter, keine Gedankenstriche, keine Emojis.

## Regeln

- Nur in `D:\THE CLASHBOT PROJECT\Orange` arbeiten. `C:` und alle anderen Ordner auf `D:` sind tabu (Ausnahme: der eigene Temp-Ordner).
- Auf dem PC läuft echtes Training und der echte Emulator **MuMu**. Nie MuMu, `MuMuManager`, `MuMuNxMain` oder ein `adb` gegen ein echtes Gerät starten, nie Prozesse beenden, die nicht aus `Orange\test` stammen. Tests laufen nur mit den Attrappen in `test/`.
- Wenig Last: Rust nur mit `CARGO_HOME='D:\THE CLASHBOT PROJECT\Orange\.cache\cargo'`, `CARGO_INCREMENTAL=0`, `--offline -j 2`, Priorität „Niedriger als normal“. Keine neuen Pakete, keine Downloads.
- Keine Konten anlegen, keine Kennwörter eingeben, nichts ins Netz schicken. Auf dem Server und in fremden Diensten nichts tun.
- `app/src/strings.json` nie von Hand ändern. Neue oder geänderte Texte kommen in die eigene `design/texte-neu-*.json` als `{"schluessel": ["Deutsch", "English"]}`, danach `python design/texte.py`. Übersetzt wird am Schluss.
- Kommentare im Code knapp und auf Englisch wie im Rest.

## Eigene Testfassung

`pwsh -File test/app.ps1 -Name kern -Port 9335` startet eine eigene App in `test/i-kern` mit eigenen Daten (Bewegung: `-Name bewegung -Port 9334`; Seiten benutzt 9333). Sprechen kann man mit ihr über `CDP_PORT=9335 node test/cdp.mjs "click:Matches" "wait:800" "shot:C:/…/bild.png"`. Die Oberfläche kommt vom laufenden Vite-Server auf Port 5179, Änderungen in `app/src` sind also sofort da, auch die der anderen. Ist die Seite gerade kaputt, weil jemand mitten in einer Änderung steckt: kurz warten.

## Schnittstelle zwischen Rust und Oberfläche

Neue Einstellungen (Vorgaben in `store.rs`):

```ts
home_view: "" | "wins" | "trophies"        // "" : Trophäen, sobald sie bekannt sind
presets: { id: string; name: string; set: Record<string, unknown> }[]   // eigene Vorlagen, hat die Oberfläche in der Hand
intro: boolean                             // true
quiet: { enabled: boolean; from: string; to: string }                   // false, "22:00", "07:00"
hotkeys: { enabled: boolean; pause: string; stop: string; mini: string }  // false, "Ctrl+Shift+F9", "…F10", "…F11"
record.keep_wins: boolean                  // true
remote_exciting: boolean                   // false
```

Zustand (`state`):

```ts
// je Bot zusätzlich
tag_busy: boolean                          // Kürzel wird gerade geholt
deck_bad: number | null                    // so viele der 8 Karten wurden erkannt; null: alles gut oder unbekannt
odd: Msg | null                            // etwas stimmt nicht (stumm, langsam, Tipps kommen nicht an)
after: { left: number | null; then: "" | "mumu" | "pc" } | null   // „noch n Matches, dann“
// einmal
off_in: number | null                      // Sekunden, bis der PC ausgeht
plan: { next: string | null; checked: string | null; bad: Msg | null } | null   // nächster Start laut Zeitplan und die Prüfung davor
undo: Msg | null                           // was Strg+Z zurücknimmt
hotkeys_bad: string[]                      // welche Kürzel schon vergeben sind ("pause", …)
```

`Row` (ein Match) zusätzlich: `sure: boolean` (Ergebnis steht fest), `opp?: string`, `gain?: number` (Trophäen), `deck?: string[]` (Karten des Gegners), `kept?: boolean`.
`Stats` zusätzlich: `rows: Row[]` (alle Matches des Tages, `recent` bleibt), `gaps: { from: number; to: number; why: Msg | null }[]` (Sekunden des Tages).

Befehle:

```
fetch_tag { id }                 holt das Kürzel aus dem Spiel; Ergebnis als state und toast
deck_fix { id }                  öffnet im Spiel den Link, der das richtige Deck übernimmt
away { id } -> Away | null       was war, seit das Fenster zuletzt zu sehen war (ab 30 Minuten und wenn etwas geschehen ist)
away_seen { id }
stop_after { id, n, then }       n = 0: nach diesem Match; then: "" | "mumu" | "pc"
stay_on                          bricht das Ausschalten ab
plan_check                       prüft sofort
undo -> Msg | null
backup_save | backup_look -> { path, lines: Msg[] } | null | backup_use { path }
match_video { id, key } -> bool  speichert die Aufnahme als Video, öffnet den Ordner

Away = { since: number; wins: number; losses: number; draws: number; restarts: number;
         events: { ts: number; text: Msg }[]; best: { date: string; t: string; why: Msg | null } | null }
```

Begründung für alles: `ideen/nutzer.md` (Nummern 1 bis 12) und `ideen/feinschliff.md` (A Bewegungen, B Funde, C Komfort).

## Abweichungen Kern

- `gaps`, `style`, `models`, `pick`, `match_detail.cards`, `Row.deck`, `Row.ticks`, `Row.kept`, `match_detail.full`, `away.restarts` und im Zustand `emulator`, `bot`, `up`, `want`, `after` und `block.kind` gibt es nicht (Wunsch des Auftraggebers: nur das Nötigste, nichts über das Modell). Damit entfallen auch die Herzschläge.
- `frames[].n` enthält den Ordner („match/bild“) und geht unverändert an `frame`. Bilder ohne Endung oder mit fremdem Muster werden abgelehnt.
- Neues Ereignis `stats {iid}`: Ergebnisse wurden nachträglich berichtigt, bitte `loadStats`.
- Neues Ereignis `mini` (ohne Inhalt): Das Tastenkürzel verlangt die kleine oder große Ansicht. Umschalten muss die Seite.
- Summen haben zusätzlich `open` (Ergebnis unklar); `draws` zählt sie nicht mit.
- `stop_after {id, n, then}`: `n = -1` heißt „Doch weiterspielen“, auch wenn schon „nach diesem Match“ galt. `after` steht nicht im Zustand, solange die Seite es nicht braucht.
- `backup_look` liefert nur `lines`, `backup_use` braucht keinen Pfad: Rust behält den geprüften Inhalt.
- `set_settings` nimmt nur an, was die Oberfläche wirklich stellt (`PUBLIC` in `store.rs`). Zahlen werden auf 0 bis 1.000.000 begrenzt. Eine neue Einstellung muss dort eingetragen werden.
- `remote_exciting` („Nur besondere Ergebnisse“): Aufs Handy kommen dann nur Siege nach Rückstand, in letzter Sekunde oder ganz knapp, dazu „Jetzt zuschauen“ bei einem spannenden Match.
- „Langsam“ warnt nur, wenn der Bot unter 2 Bildern je Sekunde liegt und zugleich unter 60 % des eigenen Üblichen. Ein immer langsamer PC bekommt also keine Warnung.
- Nach fünf Minuten und nach weiteren fünfzehn versucht der Zeitplan es noch einmal; gemeldet wird nur der erste Fehlschlag.
- Der Tagesbericht kommt auch in der Nachtruhe, weil seine Uhrzeit eigens gestellt ist.
- Die Matchliste des ersten Kontos liegt jetzt in `daten/instances/<id>/matches.jsonl`. Aus dem mitgelieferten Bot-Ordner wird sie einmal verschoben, aus einem fremden nur kopiert.
- Token und Schlüssel liegen in der Windows-Anmeldeinformationsverwaltung. Mit einem kopierten Datenordner wandern sie nicht mehr mit.
- `deck_bad` ist `true` oder `null` (die Seite fragt mit `!= null`). `odd` hat nur noch den Schlüssel `odd`, ohne Zahlen.
- Neue Aufnahmen bestehen nur aus Spielbildern ohne Einzeichnungen, ohne `trace.jsonl` und `summary.json`. Geändert dafür: `Programm/bot/vision/vision_runner.py`.
- Beim Verstecken und Minimieren wird die Seite über WebView2 unsichtbar gemeldet; `live` kommt dann nicht.
