# Gemeinsame Regeln (25.12., nachts)

**Was es ist:** „Orange“, eine Windows-App (Tauri/Rust + React/TS/Tailwind in `app`), die einen Clash-Royale-Bot startet und zeigt. Test-Werkzeuge: `test/README.md`. Lies nur, was du brauchst.

**Zeit:** Spätestens 00:30 Uhr fertig (`date`). Lieber weniger, das aber ganz. Nichts Halbes hinterlassen: `npx tsc --noEmit` in `app` muss bei Abgabe leer sein.

**Grenzen**
- Nur in `D:\THE CLASHBOT PROJECT\Orange` arbeiten. Nichts auf C:, nichts vom Bot-Training, keine echten Server, kein Netz, kein echtes MuMu, nichts herunterladen, `Programm\` nicht anfassen.
- Auf dem PC läuft ein Training: wenig Last. Rust nur, wer Rust bekommen hat, mit `-j 2`, niedriger Priorität, `CARGO_HOME='D:\THE CLASHBOT PROJECT\Orange\.cache\cargo'`, `CARGO_INCREMENTAL=0`, `--offline`. Kein Rust anfassen, solange `test/bau-laeuft` existiert.
- Eigene App-Instanz: `pwsh -File test/app.ps1 -Name <kürzel> -Port <port>`, bedienen mit `CDP_PORT=<port> node test/cdp.mjs …`. Nicht Port 9333, keine fremden Instanzen beenden. Am Ende die eigene beenden und `test\i-<kürzel>` löschen. Der Vite-Server (5179) läuft schon und lädt Änderungen aller sofort nach; eine kurz weiße Seite heißt nur, dass jemand gerade speichert.
- Nur die eigenen Dateien ändern (stehen im Auftrag). Brauchst du etwas in fremden Dateien, schreib es in den Bericht. Vor dem Schreiben neu lesen, nur gezielt ersetzen.
- Texte: nicht `strings.json` ändern, sondern `design/uebersetzung/neu-<kürzel>.json` = {schlüssel: [de,en,fr,es,it,pt,ru,zh]} schreiben und dann `python design/texte-dazu.py design/uebersetzung/neu-<kürzel>.json` aufrufen.

**Geschmack des Nutzers (fest)**
- Hell, aufgeräumt, viel Platz, nichts gedrängt, keine Seitenleisten, kein 3D. Die Orangenscheibe nur als Logo, nie blau. Keine Strahlen, nirgends.
- Jeder Satz und jede Zahl muss nötig sein; im Zweifel weglassen. Nie ein Diagramm oder Knopf ohne echte Daten dahinter.
- Nichts, was verrät, wie der Bot denkt oder welches Modell er benutzt. Keine Seite „So spielt er“, keine Karten auf dem Spielfeld, keine Handkarten.
- Neue Seiten oder größere neue Ansichten nicht einbauen, sondern erst als Bild zeigen.
- Bewegung nur über `transform`/`opacity`, nichts Endloses, `prefers-reduced-motion` beachten. Es darf nie ruckeln.

**Prüfen:** Sieh dir jedes Ergebnis selbst als Bild an, hell und dunkel, groß (1200x800) und klein (920x640), und überarbeite es mindestens zweimal, bevor du es abgibst. Keine eigenen Unter-Agenten.

**Bericht:** höchstens 12 Zeilen, einfache Sprache: was jetzt da ist, was offen ist, wo die Bilder liegen. Ein Bilderblatt nach `bewertung/s9/<kürzel>.png` (`test/blatt.py`).
