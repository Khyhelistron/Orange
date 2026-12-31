# Befunde zu Dienst und Konten (Kürzel sicher)

Stand 25.12., 23:15 Uhr. Teil A ist die Durchsicht des Entwurfs `design/konten.md`: Schlüsse aus dem Text, nichts davon ausprobiert. Teil B (bestehender Dienst, mit Beleg) und Teil C (neuer Code) folgen darunter.
Schwere: **hoch** = vor dem Einspielen lösen, **mittel** = mit einbauen, **niedrig** = wenn Zeit ist.

## A. Entwurf der Konten

### Hoch

**A1 Alte Einladungssitzungen dürfen keine Kontorechte bekommen.** `geraet` hängt an der Einladung. Wird das Konto über die Einladung gesucht, kann jeder, der früher nur den Code hatte (zweites Gerät, weitergegebener Code), Sync lesen und das Konto löschen.
→ Neue Spalte `geraet.konto` (NULL erlaubt), gesetzt nur von `register`, `login`, `recover`, `discord/login`. Alle `/v2`-Wege mit Sitzung verlangen `konto IS NOT NULL`. Alte Sitzungen laufen in `v1/renew` weiter, zählen bei `max_devices` mit und stehen in `devices`, damit man sie abmelden kann. `register` mit `session` nimmt nur Einladungssitzungen, nie den Tagescode.

**A2 Passwort und Discord nie innerhalb der Datenbanksperre.** `ausfuehren` ruft die Aktion heute in `BEGIN IMMEDIATE` auf. scrypt oder ein Aufruf bei Discord darin hält alle anderen an, nach 5 Sekunden bekommen sie `server_error`.
→ Drei Schritte: kurz lesen, ohne Datenbank rechnen, dann in einer neuen Transaktion schreiben. In der zweiten alles noch einmal prüfen: Passwort-Abdruck unverändert, Einladung nicht gesperrt, Konto noch da.

**A3 Bremsen zählen vor dem Rechnen, nicht danach.** Sonst kommen gleichzeitige Versuche von vielen Adressen alle an der Prüfung vorbei.
→ Prüfen und Zählen in einem Schritt unter derselben Sperre, bei Erfolg zurückgeben. Vor scrypt eine begrenzte Schlange: zwei rechnen, höchstens etwa 16 warten, höchstens 5 Sekunden, sonst `slow_down`. Sonst belegen wartende Anmeldungen alle 200 Verbindungen, auch die für `renew`.

**A4 Mit einer Sitzung allein lässt sich das Konto auf Dauer übernehmen.** `discord/link` braucht kein Passwort: Wer kurz am offenen PC sitzt, hängt sein eigenes Discord an. Ebenso `password` mit `old: null`, und `delete` reiner Discord-Konten verlangt nur den Namen, den `account` selbst nennt.
→ `discord/link` und `discord/unlink` verlangen `password`, wenn eines gesetzt ist. Reine Discord-Konten bestätigen `password`, `recovery`, `delete` und `totp/*` mit einem frischen Discord-Ticket (Art `bestaetigen`, gleiche Discord-Nummer, 10 Minuten, einmal). Alle Passwortprüfungen hier laufen durch dieselbe Kontobremse, sonst sind sie ein ungebremster Weg zum Raten.

**A5 Wiederherstellen muss auch Discord lösen.** Hat ein Fremder sein Discord angehängt, bleibt er nach `recover` drin.
→ `recover` löscht in einer Transaktion: alle Sitzungen, offene Tickets, Discord-Verknüpfung, TOTP; der alte Code wird dabei ersetzt (`UPDATE … WHERE abdruck = alter`, genau eine Zeile). Dasselbe bei `konto passwort-ruecksetzen`, dort auch das alte Passwort ungültig machen.

**A6 Sync und Anmeldung brauchen getrennte Datenbankdateien.** `sichern` hält das Schreibrecht, solange kopiert wird. Mit 100 Konten zu 20 MB sind das 2 GB je Sicherung, 14 davon 28 GB, und in dieser Zeit scheitern alle Anmeldungen. Eine volle Platte trifft dann ebenfalls die Anmeldung.
→ Sync und geteilte Skins in `sync.db`, eigene Sperre, höchstens zwei Sicherungen. Dazu eine Obergrenze für alles zusammen (Vorschlag 2 GB) und vor jedem großen Schreiben `shutil.disk_usage(...).free > 1 GB`, sonst eine Ablehnung.

**A7 Speicher beim Lesen großer Anfragen.** 3 MB aus vielen kleinen JSON-Objekten werden in Python ein Vielfaches davon. Vier zugleich plus zweimal scrypt können die 300 MB sprengen, dann beendet systemd den Dienst. Messwert in Teil B.
→ Deuten (`json.loads`) großer Körper nur einer zur Zeit, Körper danach sofort freigeben, je Konto nur eine große Anfrage zugleich.

**A8 `"required": false` darf nie in eine Fassung zum Weitergeben.** Sonst ist die Anmeldung für alle aus.
→ `bauen.ps1 -Weitergabe` und `build.rs` brechen ab, wenn das Feld da ist und nicht `true`. In der App zählt nur ein echtes `false`; fehlt das Feld oder ist es etwas anderes, ist die Anmeldung Pflicht.

### Mittel

**A9 Fremde können jemanden vom Anmelden abhalten.** „Nur langsamer“ heißt: Wer den Namen kennt, hält das Konto dauernd langsam. `share/get` nennt mit `by` genau diesen Namen.
→ Zwei Zähler: Konto+Adresse (10 in 15 Minuten) und Konto gesamt (100 je Stunde). Ist der zweite voll, kommen Anmeldungen mit einem `device`, das dieses Konto schon hatte, trotzdem zur Prüfung, mit eigenem Zähler. Unbekannte Namen genauso behandeln, höchstens 10 000 Einträge, die ältesten fallen heraus.

**A10 Fehler dürfen Namen nicht verraten.** → `register` prüft zuerst Einladung oder Sitzung, dann erst `name_taken`. `totp_needed`, `expired`, `revoked`, `too_many_devices` nur nach richtigem Passwort. Konto ohne Passwort, unbekannter Name und falsches Passwort: alle `bad_login` nach gleich langer Rechnung. `recover`: unbekannter Name und falscher Code gleich, beides zählt als Fehlversuch.

**A11 TOTP.** → Zeitschritt der letzten Anmeldung speichern und nur größere annehmen (sonst gilt ein mitgelesener Code noch einmal); Fenster ±1; eigener Zähler je Konto, 10 je Stunde, unabhängig von Adresse und Passwort; Vergleich mit `compare_digest`. `totp/start` legt das neue Geheimnis getrennt ab und lässt ein aktives in Ruhe. `totp/off` verlangt Passwort und Code.
Das Geheimnis muss lesbar in der Datenbank stehen und liegt damit in jeder Sicherung. Besser nur ein Salz speichern und das Geheimnis berechnen: `hmac(kontoschluessel, salz + konto_id)`, Schlüssel in einer eigenen Datei wie `tagesschluessel`, nicht in der Sicherung.

**A12 Tickets.** → Art (`register`, `totp`, `bestaetigen`), Discord-Nummer und `device` mitspeichern und beim Einlösen vergleichen. Einmal gültig, beim Einlösen in derselben Transaktion löschen; `totp`-Tickets nach 5 falschen Codes weg. Höchstens 5 offene je Discord-Nummer. Konten immer an der Discord-**Nummer** erkennen, nie am Namen.

**A13 Aufrufe bei Discord.** → Zeitgrenze 5 Sekunden, keine Weiterleitungen, Antwort höchstens 64 KB, höchstens 4 zugleich, Zertifikate prüfen, kein Text von Discord ins Protokoll. Zugriffstoken nach `/users/@me` widerrufen und nie speichern. `redirect` als ganzer Text gegen die drei Adressen, `verifier` 43 bis 128 Zeichen aus `A-Za-z0-9-._~`. `--discord-api` nur mit `https` oder `http://127.0.0.1`.
**Offen, bitte beim echten Einrichten prüfen:** ob Discord einen falschen `verifier` auch bei Anwendungen mit Client-Secret ablehnt. Tut es das nicht, schützt PKCE hier nicht, und `state` in der App ist der einzige Schutz.

**A14 `orange-admin discord einrichten` kann `/etc` nicht beschreiben.** Der Befehl läuft als Nutzer des Dienstes. → Nur diesen Befehl im Umschlag als root ausführen; Datei `root:orange-anmeldung`, 640, erst schreiben, dann umbenennen. Den Ordner nicht für den Dienst öffnen.

**A15 Inhalt der Dokumente.** `json.loads` nimmt `NaN`, `Infinity` und `1e999` an und gibt sie so wieder aus; die App kann das Dokument dann nie mehr lesen. Halbe Unicode-Zeichen (`\ud800`) scheitern beim Kodieren mit `server_error`.
→ `json.dumps(data, allow_nan=False, ensure_ascii=False, separators=(",", ":")).encode()`, `ValueError` (deckt beides ab) und `RecursionError` → `bad_request`. Dieses Ergebnis speichern und seine Länge gegen 2 MB und `quota` rechnen.

**A16 Grenzen beim Sync.** → Name genau prüfen: `settings`, `plans`, `matches:\d{4}-\d{2}:[A-Za-z0-9_-]{1,32}`, `skin:[A-Za-z0-9_-]{1,40}` (`re.fullmatch`). Größe, Anzahl und `base` in derselben Transaktion prüfen wie das Schreiben. Gelöschte zählen mit (höchstens 200 weitere), sonst wächst die Tabelle durch Anlegen und Löschen ohne Ende; ihre Versionsnummer läuft weiter. `sync/get` höchstens 4 MB je Antwort, den Rest fragt die App noch einmal an, sonst sind es bis zu 20 MB je Anfrage und 1,2 GB in der Minute.

**A17 Zeitgrenze.** 3 MB brauchen bei 1 Mbit/s 24 Sekunden, `GESAMTZEIT` ist 20. → Nach geprüfter Sitzung für diese Verbindung auf 120 Sekunden erhöhen, ebenso die Byte-Grenze `MAX_ANFRAGE`; vorher bleiben beide klein.

**A18 „Sofort weg“ stimmt nicht für Sicherungen, und Zurückspielen holt Gelöschtes zurück.** Auch alte Passwörter, Sperren und abgemeldete Geräte leben dann wieder auf. → `PRAGMA secure_delete = ON`. Gelöschte Kontonummern in eine kleine Datei neben der Datenbank schreiben (`geloescht`, nur Nummer und Zeit) und beim Start noch einmal löschen; Kontonummern nie neu vergeben (`AUTOINCREMENT`). Nach dem Zurückspielen alle Sitzungen beenden (Befehl in die Anleitung). Im Text beim Löschen: aus den Sicherungen nach 14 Tagen.

### Niedrig

**A19 Geteilte Skins.** → `share/get` nur mit gültiger Sitzung und eigener Bremse (30 in 15 Minuten): Sonst ist der Dienst ein offener Ablageplatz, und 8 Zeichen (37 Bit) sind ratbar. Festlegen, ob Gäste dürfen. Gesperrtes Konto: seine Skins nicht mehr ausliefern. Namen aus fremden Daten in `orange-admin geteilt` nur druckbar ausgeben (sonst Steuerzeichen im Terminal).

**A20 Passworttext.** → vor scrypt `unicodedata.normalize("NFC", …)`, nicht beschneiden; nicht kodierbare Zeichen → `bad_request`. Vergleich mit Name und Liste ohne Groß/Klein. `hashlib.scrypt` braucht `maxmem=64 * 1024 * 1024`, mit der Vorgabe scheitert N=2^15. Parameter neben dem Abdruck speichern, damit man sie später erhöhen kann.

**A21 Einladung nach dem Löschen.** Offen ist, ob der alte Code danach wieder ein Konto anlegen darf. → Ja, aber festhalten: Wer den Code noch kennt, kann es dann auch.

**A22 `version mindestens`** mit Tippfehler sperrt alle aus. → Nur annehmen, wenn höchstens so groß wie `neueste`.

## B. Bestehender Dienst

Ausprobiert am 25.12. gegen 23:14 Uhr an einer Kopie des Standes von 15:47 Uhr, nur auf 127.0.0.1, mit Wegwerfdaten, in Ubuntu 24.04 (Python 3.12.3, OpenSSL 3.0.13). Der echte Server wurde nicht angesprochen. Behoben ist davon noch nichts, `server/` gehört dem Server-Agenten. Zu jeder Behebung gehört ein Test.

### Mittel

**B1 Volle Platte: Angemeldete fallen nach drei Tagen heraus.** `renew` schreibt `zuletzt` und scheitert damit. *Beleg:* Dateien durften nicht mehr wachsen (`RLIMIT_FSIZE=0`): `renew` → `server_error`, während `health` weiter `{"ok": true}` meldet.
→ In `erneuern` ist nur das Lesen wichtig:
```python
antwort = einladung_antwort(einladung, jetzt)
try:
    db.execute("UPDATE geraet SET zuletzt = ? WHERE sitzung_abdruck = ?", [jetzt, sitzung])
    db.execute("COMMIT")  # hier, damit auch ein Fehler beim Festschreiben gefangen wird
except sqlite3.Error:
    if db.in_transaction:
        db.execute("ROLLBACK")
    protokoll("renew: zuletzt nicht gespeichert")
return antwort
```
Test ohne volle Platte: `CREATE TRIGGER voll BEFORE UPDATE ON geraet BEGIN SELECT RAISE(ABORT, 'voll'); END`, danach muss `renew` 200 liefern.

**B2 Zurückspielen einer Sicherung kann wirkungslos sein.** Endet der Dienst mitten im Schreiben, bleibt `anmeldung.db-journal` liegen. Die Anleitung ersetzt nur `anmeldung.db`; SQLite spielt dann das alte Journal in die neue Datei. *Beleg:* Prozess beim Schreiben beendet, Sicherung mit 1500 Einträgen eingespielt: keiner davon war danach da, und `integrity_check` meldete „ok“.
→ README, vor `install …`: `rm -f anmeldung.db-journal` (bei WAL auch `-wal` und `-shm`). Besser ein Befehl `orange-admin zurueckspielen DATEI`, der das erledigt.

**B3 `orange-admin` hält den Dienst an, solange seine Ausgabe steht.** Alle Befehle drucken innerhalb der Transaktion. *Beleg:* bei stockender Ausgabe wartete `renew` 3,7 Sekunden; ab 5 Sekunden kommt `server_error`. Es genügt Strg+S im Terminal oder `| less` bei langer Liste. Außerdem erscheint ein neuer Code, bevor er gespeichert ist.
→ in `verwaltung.main`:
```python
aus = io.StringIO()
with contextlib.redirect_stdout(aus), datenbank(args.daten) as db:
    args.aktion(db, args)
print(aus.getvalue(), end="")
```
Rückfragen (`discord einrichten`, `konto loeschen`) müssen vor der Transaktion kommen.

**B4 Frisches Zertifikat gilt auf PCs nicht, deren Uhr nachgeht.** *Beleg:* `openssl verify` mit einem Tag Rückstand: „certificate is not yet valid“. `openssl req -not_before` gibt es in OpenSSL 3.0 noch nicht, `openssl ca` geht. Ausprobiert mit 3.0.13: gültig ab 1.1.2020, dieselben Angaben (CN, DNS-Name, `CA:FALSE`), Prüfung für 2021 und 2036 in Ordnung.
→ in `einrichten.sh`; ein vorhandenes Zertifikat bleibt, die Rechte werden jedes Mal gesetzt (bricht das Skript heute zwischen Erzeugen und `chown` ab, kann der Dienst den Schlüssel nie lesen):
```bash
zertifikat() {
    if [ ! -e $EINSTELLUNGEN/zertifikat.pem ]; then
        local t; t=$(mktemp -d)
        (umask 077
        openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -sha256 -subj "/CN=$NAME" \
            -keyout "$t/schluessel.pem" -out "$t/antrag.pem" 2>/dev/null
        : >"$t/liste"
        printf '%s\n' '[ca]' 'default_ca=c' '[c]' "database=$t/liste" "new_certs_dir=$t" 'rand_serial=yes' \
            'default_md=sha256' 'policy=p' 'x509_extensions=e' '[p]' 'commonName=supplied' \
            '[e]' "subjectAltName=DNS:$NAME" 'basicConstraints=critical,CA:FALSE' >"$t/ca.cnf"
        # Gültig ab 2020: Sonst lehnen PCs es ab, deren Uhr nachgeht.
        openssl ca -batch -selfsign -notext -config "$t/ca.cnf" -keyfile "$t/schluessel.pem" -in "$t/antrag.pem" \
            -startdate 20200101000000Z -enddate "$(date -u -d '+3650 days' +%Y%m%d%H%M%SZ)" \
            -out "$t/zertifikat.pem" 2>/dev/null)
        mv "$t/schluessel.pem" $EINSTELLUNGEN/
        mv "$t/zertifikat.pem" $EINSTELLUNGEN/  # zuletzt: Daran erkennt das Skript, dass alles da ist
        rm -rf "$t"
    fi
    chown root:$NAME $EINSTELLUNGEN/schluessel.pem; chmod 640 $EINSTELLUNGEN/schluessel.pem
    chown root:root $EINSTELLUNGEN/zertifikat.pem; chmod 644 $EINSTELLUNGEN/zertifikat.pem
}
```
Nicht geprüft: ob die App (rustls) genau dieses Zertifikat annimmt. Einmal gegen den Testdienst versuchen.

**B5 Speicher beim Deuten von JSON (zu A7).** *Beleg:* 3 MB `[[[]]],…` brauchen 106 MB, `{"":0},…` 86 MB. Vier davon zugleich plus scrypt (2 × 32 MB) liegen über `MemoryMax=300M`. scrypt mit den gewählten Werten dauert hier 0,24 Sekunden, ohne `maxmem` bricht es ab.
→ siehe A7: höchstens ein `json.loads` großer Körper zur Zeit.

### Niedrig

**B6 Verbindungen einer Adresse sind nicht gebremst.** Gezählt werden nur verstandene Anfragen. *Beleg:* eine Adresse schafft 780 TLS-Verbindungen je Sekunde und lastet mehr als einen Kern aus (Dienst und Probe zusammen gemessen).
→ In `process_request` eine Bremse von 240 Verbindungen je Minute und Adresse, darüber ohne Antwort schließen; in `aufraeumen` mitnehmen.

**B7 Springt die Uhr des Servers zurück, sperrt die Bremse lange.** *Beleg:* einen Tag zurück → `Retry-After` 87 300 statt höchstens 900.
→ Die Bremse mit `time.monotonic` rechnen (eigene Variable neben `uhr`, die die Tests ebenfalls stellen).

**B8 Tagesschlüssel.** `open("x")` und dann schreiben: Bei voller Platte bleibt eine leere Datei, und der Dienst startet nicht mehr. *Beleg:* leere Datei → Abbruch mit Hinweis; Datei mit anderem Inhalt → Absturz mit `ValueError` statt Hinweis.
→ In eine Nebendatei schreiben, `fsync`, dann `replace`, alles innerhalb von `datenbank(daten)`; `ValueError` wie falsche Länge behandeln.

**B9 Sicherung.** Bei voller Platte bleibt `unfertig` liegen und belegt weiter Platz (*Beleg:* ausprobiert). Eine beschädigte Datenbank verdrängt nach 14 Tagen alle guten Sicherungen (aus dem Code).
→ `unfertig` im Fehlerfall löschen; vor `replace` `PRAGMA quick_check` auf der Kopie, bei Fehlern abbrechen und nichts Altes löschen.

**B10 Dateirechte.** Mit der `umask` einer gewöhnlichen Shell entstehen Datenbank, Schlüssel und Sicherungen mit 644 (*Beleg:* ausprobiert). Geschützt sind sie nur durch den Ordner mit 700. → `os.umask(0o077)` am Anfang beider `main`.

**B11 Einspielen ohne Probe.** `einrichten.sh` ersetzt die Dateien und startet neu; ein Fehler darin legt die Anmeldung still. → Vorher `python3 -B "$QUELLE/verwaltung.py" --help >/dev/null || abbruch …` (lädt beide Dateien), die alten Dateien behalten und zurücktauschen, wenn `antwortet` scheitert.

**B12 200 Verbindungen sind mit 50 Adressen belegt.** *Beleg:* danach wird jeder weitere abgewiesen, 69 MB Speicher, der Dienst selbst bleibt stabil. Eingeladene merken es wegen der drei Tage kaum. → Nichts im Dienst; bei einem echten Angriff in der Firewall begrenzen.

### Geprüft und in Ordnung

- 1500 zufällig verfälschte Anfragen und halbe TLS-Verbindungen: kein Fehler im Dienst, keine Verbindung blieb offen.
- Ungelesener Körper bei `slow_down`: 40 von 40 bekamen die Antwort trotzdem.
- IPv4-gemappte Adressen: nicht möglich, der Dienst hört nur auf IPv4. **Kommt IPv6 dazu**, muss die Bremse `::ffff:a.b.c.d` auf `a.b.c.d` und sonst auf das /64 zurückführen.
- Rennen bei der Gerätezahl (`BEGIN IMMEDIATE`), SQL (nur Platzhalter), Zeitvergleich des Tagescodes, Mitternacht und Zeitumstellung, Neustart: durch die 39 Tests gedeckt, sie laufen auch in Ubuntu 24.04.
- Protokoll: nur Weg, Ergebnis, Art und Ort eines Fehlers.

## C. Neuer Code

### Runde 1, 23:17 Uhr (`grund.py`, `zertifikat.py` von 23:13, `login.rs`, `discord_login.rs` von 23:13)

Gut gelöst: `geraet.konto` (A1), Tickets mit Zähler (A12), TOTP mit letztem Schritt (A11), eigene `sync.db` (A6), zufällige `ablage` und `AUTOINCREMENT` (A18), `secure_delete`; in der App `state`, `Host`, Discord-Nummer nur aus Ziffern, kein Geheimnis in Antworten an die Seite.

**C1 mittel, Server: Nach der Umstellung geht der alte Dienst nicht mehr.** *Beleg:* alter `dienst.py` auf umgestellter Datenbank: `redeem` → „table geraet has 6 columns but 5 values were supplied“. Muss der Auftraggeber zurück, kann sich niemand neu anmelden.
→ In `stufen_nehmen` vor der ersten Stufe an einer Datenbank mit Inhalt eine Kopie `sicherung/vor-konten.db` anlegen (über `backup`, nicht Datei kopieren), und in der README den Rückweg nennen.

**C2 mittel, Server: Zertifikat gilt erst ab gestern** (*Beleg:* `notBefore` = jetzt − 1 Tag). Ein PC mit leerer Pufferbatterie geht Jahre nach. → fester Beginn `20200101000000Z`; schadet nicht, die App kennt genau dieses Zertifikat.

**C3 mittel, Bau: `"required": false` ist in einer Fassung zum Weitergeben noch möglich** (A8). `build.rs` und `bauen.ps1` prüfen das Feld nicht. → `bauen.ps1 -Weitergabe` bricht ab, wenn das Feld vorhanden und nicht `true` ist, und setzt für `build.rs` eine Kennung, damit dort dasselbe gilt.

**C4 mittel, App (`login.rs`, `ask`): Falsche PC-Uhr sieht aus wie „nicht erreichbar“.** Das bestehende Zertifikat bleibt, also trifft es jeden PC, dessen Uhr vor dem 25.12.2026 steht, und niemand erfährt den Grund. → Im Fehlertext von ureq nach `certificate not valid yet` und `certificate expired` sehen und dafür eine eigene Meldung zeigen („Die Uhr dieses PCs geht falsch.“). Ins Protokoll besser nur die Art des Fehlers (Zeitgrenze, Name, Verbindung, Zertifikat) als `e.to_string()`. Geheimes steht nach Durchsicht von ureq 3.6 nicht darin.

**C5 niedrig, App (`enter`): Abmelden während einer laufenden Anmeldung wirkt nicht.** `sign_out` erhöht `turn` und löscht `busy`; die späte Antwort wird trotzdem übernommen. → `turn` beim Start merken; stimmt er bei der Antwort nicht mehr, die neue Sitzung mit `leave` zurückgeben und nichts speichern. (Aus dem Code.)

**C6 niedrig, App (`discord_login::wait`): Bis zu 5 Sekunden Verzögerung.** `thread::scope` wartet am Ende auf alle Verbindungen, auch auf die, die Browser auf Vorrat öffnen und nie benutzen. → Lesezeit auf 1 Sekunde oder Fäden ohne `scope`. (Aus dem Code.)

**C7 niedrig, Server: `BEGIN IMMEDIATE` mit `ATTACH` sperrt beide Dateien.** Während ein Dokument geschrieben wird, warten also auch Anmeldungen. → Bei Sync erst die Sitzung mit eigener, kurzer Verbindung prüfen, dann nur `sync.db` öffnen; beide zusammen nur beim Löschen eines Kontos.

**Noch offen aus B in `grund.py`:** B8 (Tagesschlüssel wird weiter mit `open("x")` geschrieben).

### In der App erledigt (sicher)

- `store.rs`: `ORANGE_DATA_DIR` gilt nur noch in Debug-Fassungen.
- `guard.rs`: Der Test, der Testschalter in der fertigen Fassung verbietet, nimmt `ORANGE_DATA_DIR` nicht mehr allgemein aus und erkennt auch `cfg!(debug_assertions) || …`.
- `remote.rs`: Kopplungscode und Bremse rechnen nicht mehr mit der Uhr des PCs. Zurückgestellt um einen Tag hätte sie nach vielen fremden Versuchen auch den Besitzer einen Tag lang ausgesperrt.

**Bleibt in fremden Dateien:** `safe.rs:7` und `app.rs:318` sehen auch in der fertigen Fassung noch nach `ORANGE_DATA_DIR` (anderer Eintrag im Windows-Tresor; der PC wird nicht ausgeschaltet). → In beiden Zeilen die Abfrage der Variable streichen, dann die Liste `known` in `guard.rs` leeren. **Vorher** `test/dauertest.ps1` auf die Debug-Fassung stellen: Es startet als einziges die fertige und würde sonst in die echten Tresor-Einträge schreiben.

### Runde 2, 23:18 Uhr (`konten.py` von 23:16, nur gelesen)

Gut gelöst: Rechnen und Discord außerhalb der Datenbank mit erneuter Prüfung (A2), begrenzte Schlange (A3), bekannte Geräte mit eigener Bremse (A9), Reihenfolge der Fehler (A10), TOTP maskiert und nicht wiederholbar (A11), Tickets an Gerät, Art und Discord-Nummer gebunden (A12), `recover` löst Discord (A5).

**C8 hoch: Der Rat beim beschädigten Tagesschlüssel zerstört jetzt alle zweiten Faktoren.** `maskieren` hängt an `tagesschluessel`, `anlegen` rät aber weiter „Löschen und neu starten, dann entsteht ein neuer“, und die Datei liegt in keiner Sicherung. Danach kommt niemand mit zweitem Faktor mehr ohne Wiederherstellungscode hinein.
→ Meldung ändern („aus der eigenen Kopie zurückholen; ohne sie …“), einen neuen Schlüssel nur erzeugen, wenn es noch kein Konto mit `totp` gibt, sonst abbrechen. In die README: `tagesschluessel` einmal getrennt aufheben, wie den Zertifikatsschlüssel. B8 (unterbrochenes Schreiben) damit unbedingt mitbeheben.

**C9 mittel: Mit einer Sitzung allein lässt sich ein reines Discord-Konto übernehmen** (A4, noch offen). `passwort_aendern` mit `old: null`, `discord_verbinden` (ersetzt das vorhandene Discord durch ein anderes) und `loeschen` verlangen bei Konten ohne Passwort nur die Sitzung.
→ Für diese drei `v.discord_fragen()` mit `code`/`verifier`/`redirect` verlangen und `wer[0] == konto["discord_id"]` prüfen. Beim Verbinden ohne Passwort: nur ablehnen, wenn schon ein anderes Discord daran hängt (`need_password`). Das braucht je ein Feld mehr in der App; geht das heute nicht mehr, wenigstens das Verbinden so absichern und den Rest als offen nennen.

**C10 mittel: `recover` kann an fremden Altsitzungen scheitern.** `konto_schliessen` löscht nur Geräte mit `konto = ?`. Belegen alte Sitzungen, die nur mit dem Code entstanden sind, alle Plätze, endet `recover` mit `too_many_devices`, und `login` ebenso: Der Besitzer kommt nicht mehr hinein, um sie abzumelden.
→ `DELETE FROM geraet WHERE einladung = ?` wie in `andere_abmelden`.

**C11 niedrig: `discord/unlink` ohne Passwort.** Es ist immer eines gesetzt, also auch danach fragen (`bestaetigt`), wie bei `totp/off`.

**C12 niedrig: Reihenfolge beim Löschen.** `geloescht_merken` läuft nach dem Festschreiben. Bei voller Platte ist das Konto weg, die App bekommt `server_error`, und eine Sicherung holt es zurück. → Vorher in die Datei schreiben, dann löschen.

**C13 niedrig: `konto_der_sitzung` schreibt `zuletzt` im selben Vorgang** und scheitert bei voller Platte wie B1. → Dieselbe Behandlung.

### Runde 3, 23:21 Uhr (`ablage.py`, `discord_tausch.py`; `dienst.py` erst halb umgebaut, dessen Eingang prüfe ich, wenn er fertig ist)

Gut gelöst: strenge Dokumentnamen, `packen` ohne `NaN` und halbe Zeichen, immer nur eine große Anfrage beim Deuten, Grenze für alles zusammen und freier Platz, gesperrte Konten liefern keine Skins mehr aus, Skinnamen druckbar, Bremse zählt vorher und gibt zurück, Discord ohne Weiterleitungen und mit Widerruf.

**C14 mittel: Der Speicher reicht im ungünstigsten Fall nicht.** Vier Antworten zu 20 MB (`sync/get`), eine Anfrage beim Deuten (gemessen bis 106 MB), zweimal scrypt (64 MB) und der Dienst selbst mit vollen Verbindungen (gemessen 69 MB) ergeben zusammen rund 320 MB, erlaubt sind 300. systemd beendet dann alles, auch laufende Anmeldungen. (Gerechnet aus Einzelmessungen, nicht zusammen ausprobiert.)
→ `sync/get` auf 4 MB je Antwort begrenzen und den Rest nachfragen lassen (A16), oder `MemoryMax=600M`. Beides ist eine Zeile.

**C15 niedrig: Ob Discord den Namen `Orange` als `User-Agent` annimmt,** zeigt erst der echte Versuch; Discord verlangt für seine Schnittstelle die Form `DiscordBot (Adresse, Fassung)`. Zusammen mit dem falschen `verifier` aus A13 beim Einrichten prüfen.

### Runde 4, 23:26 Uhr (ganzer neuer Dienst, Kopien von 23:22 bis 23:25, ausprobiert)

Alles auf 127.0.0.1 in Ubuntu 24.04, mit Wegwerfkonten und dem nachgemachten Discord aus `testdienst.py`.

**Erledigt und bestätigt:** C1 (der alte Dienst läuft auf der umgestellten Datenbank, danach startet der neue wieder), C8, C9 beim Ersetzen von Discord, C10, B1 für `renew`. **C14 nehme ich zurück:** drei Antworten zu 18 MB, eine Anfrage voller kleiner Listen und sechs Anmeldungen zugleich brauchten höchstens 168 MB.

**C16 mittel: Bei voller Platte startet der neue Dienst nicht mehr, der alte tat es.** *Beleg:* `RLIMIT_FSIZE=0`: `nachraeumen` → „disk I/O error“ beim Festschreiben, auch wenn es nichts zu löschen gibt. Ursache: `BEGIN IMMEDIATE` mit angehängter `sync.db` öffnet beide zum Schreiben, und SQLite legt dann bei jedem Festschreiben ein gemeinsames Journal an. Deshalb scheitern auch `account` und `sync/list`, die nur lesen, und jede solche Abfrage schreibt unnötig auf die Platte.
→ `datenbank(daten, sync=False, nur_lesen=False)`: zum Lesen `BEGIN` statt `BEGIN IMMEDIATE`; für `konto_zeigen`, `liste`, `holen`, `geteilte_liste`. `zuletzt` dort nicht im selben Vorgang schreiben (C13). `nachraeumen` zuerst lesend fragen, ob es etwas zu tun gibt, und beim Start `sqlite3.Error`/`OSError` nur ins Protokoll schreiben. Test: Dienst mit `RLIMIT_FSIZE=0` starten (nur Linux), sonst mit einem Trigger.

**C17 mittel: Fremde halten einen neuen PC beliebig lange fern** (A9). *Beleg:* zwölf Adressen fragten einmal je Sekunde nach einem bekannten Namen; der Besitzer kam mit richtigem Passwort von einem neuen PC in 20 von 20 Versuchen nicht durch (`slow_down`). Sein bekannter PC kam hinein. Ursache: `Verzoegerung` lässt alle 30 Sekunden einen durch, und das ist immer der, der öfter fragt.
→ Verzögerung nach Konto **und Adresse** führen (5 frei, dann bis 30 Sekunden), dazu eine Obergrenze je Konto von 300 in der Stunde. Dann braucht ein Angreifer dauerhaft viele Adressen, und 300 je Stunde reichen bei Passwörtern ab 10 Zeichen nicht zum Raten. Bei `recover` ebenso; der Code hat 73 Bit, dort genügt die Adresse.

**C9 teilweise offen:** *Beleg:* bei einem reinen Discord-Konto setzt `password` mit der Sitzung allein ein neues Passwort (200). `delete` verlangt nur den Namen. → wie in C9, oder bewusst so lassen und in `konten.md` festhalten.

**Geprüft und in Ordnung:**
- Altsitzungen ohne Konto: sechs Kontowege ausprobiert, alle `use_account`; `v1/renew` läuft weiter.
- TOTP: derselbe Code ein zweites Mal → `bad_totp`; zwölf Adressen mit falschen Codes werden gemeinsam gebremst.
- Falscher `verifier` → `discord_failed` (am nachgemachten Discord; das echte bleibt offen, A13).
- Antwortzeiten bekannter und unbekannter Namen: 210 bis 270 ms, zwei Arten ungültiger Namen liegen ebenso weit auseinander wie bekannte und unbekannte. `recover`: 1,6 und 1,7 ms.
- 1900 zufällige Anfragen an alle v2-Wege: kein `server_error`.
- Passwort, Sitzung, Wiederherstellungscode: in keiner Datei und nicht im Protokoll.

### Runde 5, 23:27 Uhr (App: `sync.rs`, `skins.rs`, `login.rs`, `discord_login.rs`, Stand 23:21)

Gut gelöst: nur eine feste Liste von Einstellungen geht hinaus (keine Schlüssel, keine Kopplung, keine Kürzel, Handykennungen oder Pfade), Hereinkommendes wird Feld für Feld geprüft, nichts wird ohne Kopie überschrieben, verlorene Daten beim Dienst löschen hier nichts, ein anderes Konto auf demselben PC beginnt mit ausgeschaltetem Sync, Skins laufen auch in Rust durch die gleichen Grenzen wie eine fremde Datei. Kein neuer Fund mit Folgen für die Sicherheit.

**Erledigt:** C3 (`bauen.ps1` setzt `required` jetzt selbst). **Noch offen in der App:** C4 (falsche PC-Uhr), C5 (Abmelden während einer Anmeldung), C6 (bis 5 Sekunden warten).

**C18 niedrig: Gegnernamen gehen mit in den Sync** (`pack_battle`, Feld `o`). Das sind Namen Dritter auf dem Server des Besitzers. → bewusst entscheiden und beim Schalter mit einem Satz sagen, oder weglassen.

### Runde 6, 23:38 Uhr (Dienst von 23:36 mit `updates.py` und `berichte.py`; App mit `update.rs`, `report.rs`)

**Erledigt:** C16 (volle Platte: Start, `renew`, Lesen gehen), C17 (unter Beschuss von zwölf Adressen kam der neue PC in 20 von 20 Versuchen hinein), C2, C12, C13, B2, B3, B7 bis B11, in der App C4 und C5. C16 und C17 sind nachgemessen, C2, C12, C13, B2, B3 und B7 bis B11 nur im Code nachgelesen, C4 und C5 über Code und vorhandene Tests. Alle 166 Tests des Dienstes laufen in Ubuntu 24.04 durch.

**C19 niedrig: Fehlt `anmeldung.db` oder wird eine alte zurückgespielt, löscht der nächste Start die Sync-Daten aller Konten, die nicht darin stehen.** *Beleg:* Datei entfernt, `anlegen` + `nachraeumen`: 1 Dokument vorher, 0 nachher. Die PCs haben ihre Daten noch, die Sicherung von `sync.db` auch.
→ Beim Start nur löschen, was in `geloescht` steht. Verwaiste Ablagen ohne Eintrag dort erst nach 30 Tagen, oder nur mit einem eigenen Befehl.

**C20 niedrig: `lesen=True` verhindert Schreiben nicht.** *Beleg:* `CREATE TABLE` ging darin durch. → nach dem Öffnen `PRAGMA query_only = ON`, dann fällt ein Versehen im Test auf.

**C9 bleibt teilweise offen** (Passwort setzen und Löschen beim reinen Discord-Konto nur mit der Sitzung).

**C11 bleibt offen** (`discord/unlink` fragt nicht nach dem Passwort).

**Updates: der Weg ist sicher gebaut.** Die Unterschrift wird vor allem anderen geprüft, sie deckt Version, Größe, Prüfsumme und Art ab, ältere Fassungen werden abgelehnt, das Laden hat eine Obergrenze, und eingesetzt wird nur auf Klick. Wer den Server übernimmt, kann Updates nur zurückhalten. Zwei Punkte vor der ersten Weitergabe:
- **U1 mittel: Der Schlüssel braucht eine Sicherung.** Er liegt nur auf dem Bau-PC und nur für diesen Windows-Nutzer lesbar. Geht er verloren, bekommt keine verteilte Fassung je wieder ein Update. → `python test/update.py exportieren DATEI`, das Passwort gibt der Besitzer selbst ein. Ob es die Sicherung schon gibt, weiß ich nicht.
- **U2 niedrig: Es gibt keinen Ersatzschlüssel.** Wird der Schlüssel gestohlen, lässt er sich in verteilten Fassungen nicht mehr sperren. → Einen zweiten öffentlichen Schlüssel jetzt mit einbauen, dessen geheimer Teil nur in der Sicherung liegt. Später geht das nicht mehr ohne neue Verteilung von Hand.

**Fehlerberichte: gut gelöst.** Aus dem Protokoll gehen nur bekannte Sätze hinaus, der Rest wird zu „…“; der Dienst begrenzt Größe und Anzahl und macht Steuerzeichen vor der Anzeige unschädlich.

### Runde 7, 23:50 Uhr (Dienst von 23:46, App von 23:47)

**Erledigt:** C9 (neuer Weg `discord/confirm`: Der Nachweis gilt nur für diese Sitzung, dieses Konto und dasselbe Discord, nur einmal und nur kurz, und meldet nirgends an), C11, C18 (Gegnernamen bleiben auf dem PC), C19 (Daten ohne Konto erst nach 30 Tagen weg), C20 (`query_only`). Nachgelesen im Code, dazu alle 176 Tests des Dienstes in Ubuntu 24.04 und 135 Tests der App.

**C21 niedrig: Ein reines Discord-Konto lässt sich nach Ablauf oder Sperre der Einladung nicht mehr löschen.** `delete` soll dann noch gehen (`test_loeschen_geht_auch_abgelaufen`), verlangt ohne Passwort aber `discord/confirm`, und das lehnt mit `expired` ab. *Beleg:* 40 Tage später: `confirm` → `expired`, `delete` → `need_confirm`.
→ In `discord_bestaetigen` beide Male `auch_abgelaufen=True`: `v.konto_lesen(True)` und `v.konto(db, True)`. Mehr Rechte entstehen dadurch nicht, alle anderen Wege prüfen das Ablaufen selbst. Test: wie `test_loeschen_geht_auch_abgelaufen`, mit `nur_discord()`.
