# Sicherheitsprüfung Orange und Anmeldedienst, 25.12.2026

Stand des Codes: 25.12., 15:44 Uhr. Während der Prüfung wurde an den Rust-Dateien gearbeitet; die mittleren Funde sind an diesem Stand ein zweites Mal geprüft, Zeilennummern können sich weiter verschieben. Nur gelesen: App, Tests und Dienst wurden nicht ausgeführt. Wo eine Wirkung deshalb nur aus dem Code folgt, steht „nicht ausprobiert“.

Pfade ohne Zusatz: `app/src-tauri/src/` (`.rs`), `app/src/` (`.ts`, `.tsx`), `server/` (`.py`).

**Ergebnis: kein hoher Fund, 7 mittlere, 17 niedrige.**

## Was gut ist

Fremde Skins, Presets und Codes werden Feld für Feld gegen feste Listen und Grenzen neu aufgebaut, Dateinamen von der Seite werden in Rust geprüft, kein fremder Text gelangt in eine adb-Shell, und fremde Webseiten (Supercell-Fenster) kommen nicht an die Befehle der App. Der Anmeldedienst speichert Codes und Sitzungen nur als Prüfsumme, bremst, begrenzt und protokolliert sauber, und die App prüft sein Zertifikat gegen genau das mitgegebene und hält die Sitzung in der Windows-Anmeldeinformationsverwaltung.

## Mittel

### M1 Telegram: Eine Kopplung in einer Gruppe gibt allen dort die Steuerung
`telegram.rs:82-83, 99-111`

Geprüft wird nur `chat.id`, nie `chat.type` oder `from.id`. Schreibt der Besitzer `/pair CODE` in eine Gruppe, in der der Bot ist, darf danach jedes Mitglied starten, stoppen, den Zeitplan ändern und Bildschirmfotos holen, und alle lesen die Berichte mit. Über den QR-Code und Link entsteht ein Einzelchat, der Fall tritt also nur beim Eintippen auf.

**Behebung:** nur `chat.type == "private"` annehmen, sonst nichts antworten.

### M2 Discord: Kopplung in einem Serverkanal macht Berichte und Bilder öffentlich
`discord.rs:197` (merkt den Kanal), `:52-57` (alle Meldungen dorthin), `:209-211` (Antwort ohne `flags: 64`)

Steuern darf nur der gekoppelte Nutzer. Ergebnisse, Störungen, Bildschirmfotos und Antworten sehen aber alle, die den Kanal lesen können.

**Behebung:** Antwort mit `{"type": 5, "data": {"flags": 64}}`; Meldungen als Direktnachricht schicken oder nur in Direktnachrichten koppeln.

### M3 Bilder einer anderen App gehen an Telegram und Discord
`bot.rs:761-765` → `:809` (`alert(why, true, true)`) → `app.rs:146-153`

Liegt zweimal hintereinander eine andere App vorn, meldet Orange das mit einem Bildschirmfoto, und zwar genau von dieser anderen App. `remote_incidents` ist ab Werk an (`store.rs`, `defaults`). Auf einem echten Handy können das Nachrichten, Bank oder Fotos sein. Dasselbe gilt für `/screenshot` (`remote.rs:135`) und die regelmäßigen Bilder (`app.rs:219-226`).

**Behebung:** für Messenger nur knipsen, wenn `focus()` das Spiel nennt, sonst nur Text schicken.

### M4 Geheimnisse stehen im Klartext in settings.json, jetzt auch in den Tageskopien
`store.rs:145-150` (schreibt alles), `store.rs:25` (Ordner `daten` neben dem Programm), `backup.rs:22-34, 43` (Kopien)

Telegram- und Discord-Token, Supercell-Schlüssel, Chat-Nummer und E-Mail liegen lesbar in der Datei. Mit `daten` neben der exe wandern sie beim Weitergeben des Ordners mit. Laufwerk D: ist exFAT, kennt also keine Rechte: Jeder Benutzer dieses PCs kann dort lesen. Das neue `backup.rs` (noch nicht angeschlossen) kopiert die Datei täglich. Ein gelöschter Token bleibt dadurch bis zu sieben Kopien lang liegen, in `settings.defekt.json` auf Dauer.

**Behebung:** die drei Geheimnisse in die Windows-Anmeldeinformationsverwaltung legen (gibt es in `login.rs:442-478` schon). Mindestens: aus `sicherung/` herausnehmen.

### M5 Die Anmeldung entfällt, wenn man eine Textdatei löscht
`login.rs:250-255, 268, 281`

Fehlt `anmeldung.json`, gilt „niemand muss sich anmelden“, und `check()` sagt Ja. Wer gesperrt wird oder nie einen Code hatte, löscht die Datei und spielt weiter. Umgekehrt fällt es nicht auf, wenn die Datei beim Packen vergessen wird: `tauri.conf.json` packt sie nicht ein, und in `Programm/` liegt keine. `server/README.md:86` verlangt ausdrücklich das **eingebaute** Zertifikat. (Wer das Programm selbst verändert, kommt immer vorbei; hier genügt aber der Explorer.)

**Behebung:** Adresse und Zertifikat beim Bauen einbetten (`include_str!`); die Datei nur bei `debug_assertions` lesen, und den Release-Bau ohne sie scheitern lassen.

### M6 Fremde Skins: Bild und Ton ohne Grenze für Maße und Dauer
`skin.ts:143-157` (nur erste Bytes und etwa 9 MB), `Skins.tsx:56-64`, `main.tsx:140-142`, `Back.tsx:57`, `sound.ts:17`

Nur eigene Uploads werden verkleinert (`Skins.tsx:165-178`), geladene Skins nicht. Ein kleines PNG mit riesigen Maßen oder eine stundenlange, stille Tondatei wird ganz entpackt. Der Skin wird gespeichert, sofort getragen und bei jedem Start wieder geladen; die App könnte also dauerhaft unbenutzbar sein, bis jemand die Datei von Hand löscht. Nicht ausprobiert.

**Behebung:** in `unpack` nur annehmen, was Orange selbst erzeugt: WebP mit höchstens 2560 Pixeln je Seite (steht im Dateikopf) und WAV bis etwa 1,6 MB.

### M7 Der Weitergabe-Ordner enthält Dinge vom Entwickler-PC und ist veraltet
`Programm/` (nur Namen und Rechte angesehen)

- `Programm/daten/webview/EBWebView`: Browserprofil vom Entwickler-PC. Der Ordner `daten` schaltet beim Empfänger außerdem die Ablage neben dem Programm ein (siehe M4).
- `Programm/bot/vision/`: über 30 Entwicklungsskripte (`train_*.py`, `build_dataset.py`, `export_training.py`, `mine_hard.py`, `replay_*.py`, `sim_*.py` …), dazu `Clashbot-Engine/native_runner/training` und `tools/experiments`.
- `Clashbot-Engine/checkpoints`: fünf Modelle, eingestellt ist nur `hog26-specialist2.pt`.
- `Programm/Orange.exe` ist vom 24.12.: ohne Anmeldung und ohne die heutigen Bereinigungen.

**Behebung:** den Ordner per Skript mit einer Positivliste neu bauen, ohne `daten`.

## Niedrig

**N1 Alte Telegram-Befehle laufen nach.** `telegram.rs:45, 66, 76-83`: Beginnt bei `offset 0`, `date` wird nicht geprüft. Ein `/startbot`, das bei ausgeschaltetem PC geschickt wurde, startet den Bot beim nächsten Start (Telegram hebt Nachrichten bis zu 24 Stunden auf). *Behebung:* Nachrichten, die älter als zwei Minuten sind, übergehen.

**N2 Fremde können die Kopplung stören.** `remote.rs:46-51`, `telegram.rs:99-110`: Raten ist aussichtslos (6 Ziffern, ein Versuch, 10 Minuten), aber jedes `/pair x` eines Fremden löscht den Code, und jede fremde Nachricht wird in derselben Schleife beantwortet. *Behebung:* fünf Versuche erlauben, Fremden nur auf `/pair` und `/start` antworten.

**N3 Ein eingefügter Preset-Code gilt sofort.** `Plans.tsx:42-48`: Er kann den Zeitplan einschalten und Grenzen aufheben, der Bot startet dann eventuell gleich. Die Werte selbst sind sauber geprüft. „Rückgängig“ wirkt noch nicht (N4). *Behebung:* nur zur Liste hinzufügen, nicht anwenden.

**N4 Sicherung und Rückgängig sind halb fertig.** Die Oberfläche ruft `undo`, `backup_save`, `backup_look`, `backup_use`, `plan_check`, `away_seen` und `stay_on` (`store.ts:72`, `Settings.tsx:87, 222-229`, `Start.tsx:83, 134`), in `lib.rs` steht davon nichts. `backup.rs` filtert den Import gut: keine Geheimnisse, Pfade, Modelle oder Gerätenummern. Offen ist der Pfad: `backup_use` bekommt ihn von der Seite (`Settings.tsx:229`). *Behebung:* den geprüften Inhalt zwischen `look` und `use` in Rust behalten.

**N5 `set_settings` nimmt noch Kopplungen an.** `store.rs:64, 154-159`: Programmpfade und Modell sind inzwischen gesperrt, das war vorher ein mittlerer Fund. Weiter setzbar sind `telegram.chat_id`, `discord.user_id` und `channel_id`; eine Skriptlücke in der Seite könnte so einen fremden Chat koppeln. Zahlen haben keine Grenzen. *Behebung:* diese drei Felder nur leeren lassen.

**N6 MuMu-Installer zwischen Prüfung und Start austauschbar.** `setup.rs:356-357`, `installer.rs:162-164`: Die Datei liegt in einem Ordner, den der Nutzer beschreiben kann, und läuft mit Administratorrechten. Ein Programm ohne diese Rechte kann sie dazwischen ersetzen. Die Signatur wird nur auf „enthält netease“ geprüft (`setup.rs:294`). *Behebung:* Datei von der Prüfung bis zum Start ohne Schreibfreigabe offen halten, `O=` genau vergleichen.

**N7 Windows-Programme ohne vollen Pfad.** `powershell.exe` (`setup.rs:236, 278, 338`, auch im Administrator-Prozess), `tasklist.exe` (`installer.rs:63`), `rundll32.exe`, `explorer.exe` (`app.rs:484, 514`): Eine gleichnamige Datei im Programmordner kann vorgehen; auf exFAT darf sie jeder Benutzer dort ablegen. *Behebung:* `C:\Windows\System32\…` wie bei `taskkill` (`bot.rs:874`).

**N8 Anführungszeichen für PowerShell.** `setup.rs:274-276` verdoppelt nur `'`. PowerShell wertet auch `’ ‘ ‚ ‛` so; ein Ordner mit `’` im Namen bricht den Befehl in `:235` und `:293`. *Behebung:* alle Varianten verdoppeln.

**N9 Test-Schalter in der Endfassung.** `ORANGE_BROWSER_ARGS` (`lib.rs:46`, damit geht etwa Fernsteuern des Fensters über einen Debug-Port) und `ORANGE_MUMU_URL` (`setup.rs:190`) gelten auch im Release, anders als die übrigen. *Behebung:* `cfg!(debug_assertions)` davor.

**N10 Datei ins Fenster ziehen, während `<Drop/>` fehlt.** `main.tsx:115, 128` (Einrichtung und kleine Ansicht), `lib.rs:43-47` ohne `on_navigation`: Das Fenster kann zur abgelegten Datei wechseln. Befehlsrechte hat sie dort nicht. Nicht ausprobiert. *Behebung:* `on_navigation` nur für die eigene Adresse erlauben.

**N11 Supercell-Fenster prüft die Herkunft nicht.** `setup/account.rs:33, 46, 130-132`: Vor dem Ausfüllen von E-Mail und Passwort zählt nur `location.hash`. Leitet die Seite um, würde auch eine fremde Seite ausgefüllt. *Behebung:* `location.origin` mitprüfen.

**N12 Kaputte Dateien stoppen den Start.** `skins.rs:31-32`: Eine Skin-Datei, deren Inhalt kein Objekt ist, löst einen Panic aus; `await loadSkins()` (`main.tsx:140`) käme dann wohl nie zurück, das Fenster erschiene nicht. `store.rs:121`: `instances` ohne `id` führt zu einer leeren Liste und `bots()[0]` bricht ab (`app.rs:78, 291`). Nicht ausprobiert. `skins()` liest zudem bis zu 200 Dateien zu je 40 MB ganz ein. *Behebung:* `is_object()` und `id` vorher prüfen.

**N13 adb und MuMu aus fremd beschreibbaren Orten.** `emulator.rs:93, 101, 106, 113`: `D:\Program Files\Netease` und `adb.exe` aus dem PATH werden ungeprüft gestartet. *Behebung:* den festen D:-Pfad streichen, der Eintrag in der Registrierung reicht.

**N14 Der Supercell-Schlüssel geht über einen Dritten.** `trophies.rs:9, 50`: Schlüssel und Spieler-Tag laufen über `proxy.royaleapi.dev`. Der Schlüssel gilt nur für dessen Adresse, aber in den Texten der App steht davon nichts. *Behebung:* ein Satz beim Zugang für die Trophäen.

**N15 Was noch nach außen zeigt.**
- `Programm/Orange.exe` enthält 825-mal den Pfad `D:\THE CLASHBOT PROJECT\…` → beim Bauen `--remap-path-prefix`.
- `login.rs:258, 290` nennt den vollen Pfad von `anmeldung.json` in Protokoll und Fenster, in `%APPDATA%` also mit Windows-Benutzername → nur den Dateinamen.
- `tag.rs:91` schreibt den Spieler-Tag ins Protokoll.
- `bot.rs:835`, `emulator.rs:384` geben der Seite die Gerätenummer.
- `settings.json` nennt weiter das Modell (`store.rs:69`).
- `bot.rs:232-234`: Die Matchliste des ersten Kontos mit Gegnernamen liegt im Programmordner und wandert beim Weitergeben mit → nach `data_dir()`.
- Bereits behoben: Modellspalte in der CSV, rohe Bot-Zeilen im Protokoll der Endfassung, Bot-Pfad in `get_state`.

**N16 Bot-Paket ohne Prüfsummen.** `test/bot-paket.ps1:7-13`: `torchvision`, `pillow`, `requests` und andere ohne feste Version, zwei Paketquellen gemischt, keine Hashes; `python.exe` wird erst nach dem Entpacken geprüft, die übrigen Dateien des Archivs gar nicht. Betrifft nur den Bau-PC, landet aber bei allen. *Behebung:* Liste mit Versionen und `--require-hashes`.

**N17 Anmeldedienst lässt sich blockieren.** `dienst.py:44-46, 473-483`: Acht Adressen mit je acht offenen Verbindungen belegen alle 64 Plätze; Anmelden steht dann, eingeladene PCs laufen bis zu drei Tage weiter. `:250-251`: Mit gültigem Tagescode wächst `tagessitzung` eine Woche lang ohne Obergrenze. `:393-400`: Zu viele falsche Codes sperren das Einlösen für alle hinter derselben Adresse. *Behebung:* Verbindungen je Adresse in der Firewall begrenzen und Tagessitzungen deckeln.

## Offen

- Ob das mitgelieferte Paket `ultralytics` selbst nachlädt oder Statistik sendet, wurde nicht geprüft. `bot.rs` setzt dafür keine Umgebungsvariable; `Programm/` war nur nach Namen zu prüfen.
- `video.rs`, `hotkeys.rs`, `events.rs` und `backup.rs` sind neu und noch nicht in `lib.rs` angeschlossen. In den ersten drei fand sich nichts; nach dem Anschluss gehören die neuen Befehle noch einmal geprüft.
- `Orange.exe` ist nicht signiert (`ffmpeg.exe` und `tesseract.exe` auch nicht). Einen Weg für automatische Updates gibt es nicht, also auch keinen angreifbaren.
- Echte Geheimnisse wurden in den Testeinstellungen nicht gefunden, nur kurze Testwerte.
