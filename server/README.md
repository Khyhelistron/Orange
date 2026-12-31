# Orange-Anmeldung

Kleiner Dienst, bei dem sich Orange anmeldet: mit einem Konto, mit einer persönlichen Einladung oder mit dem Tagescode. Konten können ihre Einstellungen abgleichen und Skins teilen. Python 3.12 ohne weitere Pakete, SQLite, HTTPS mit eigenem Zertifikat.

| Datei | Inhalt |
| --- | --- |
| `dienst.py` | der Eingang: HTTPS, Bremsen, Einladungen, Tagescode |
| `konten.py` | Konten: Passwort, zweiter Faktor, Geräte, Löschen |
| `discord_tausch.py` | fragt Discord, wer sich anmeldet |
| `ablage.py` | Sync und geteilte Skins |
| `berichte.py` | Fehlerberichte aus der App |
| `updates.py` | neue Fassungen der App verteilen |
| `modelle.py` | gibt das Spielmodell nur einem gültigen Konto |
| `grund.py` | Codes und Datenbank |
| `verwaltung.py` | die Befehle von `orange-admin` |
| `zertifikat.py` | erzeugt beim ersten Mal Schlüssel und Zertifikat |
| `einrichten.sh`, `orange-anmeldung.service` | einrichten, aktualisieren, entfernen; systemd-Unit |
| `test_*.py` | Tests |
| `testdienst.py`, `TESTDIENST.md` | der Dienst zum Ausprobieren auf dem eigenen PC |

## Einrichten

Ubuntu 24.04. Den Ordner `server` auf den Server kopieren, dort:

```bash
sudo bash einrichten.sh                # Port 8443
sudo bash einrichten.sh --port 9443    # anderer Port, 1024 bis 65535
```

Das Skript legt den Nutzer `orange-anmeldung` an, erzeugt das Zertifikat, startet den Dienst, richtet die tägliche Sicherung ein und nennt am Ende den Fingerabdruck des Zertifikats. Es installiert keine Pakete; fehlt etwas, sagt es, was. Den Port muss die Firewall durchlassen, auch die des Anbieters. Der Dienst hört nur auf IPv4. Läuft `ufw`, setzt das Skript zusätzlich `ufw limit` auf den Port: sechs neue Verbindungen je 30 Sekunden und Adresse. Das ist die Regel gegen den Angriff mit vielen Adressen und stummen Verbindungen, den der Dienst allein nicht abwehren kann (`design/schutz/befunde-server.md`, B12).

**Aktualisieren:** neue Dateien kopieren und das Skript noch einmal starten. Daten, Zertifikat, Port und Einladungen bleiben, die Datenbank wird von selbst umgestellt. Antwortet der neue Dienst nicht, holt das Skript die bisherige Fassung zurück. Der Stand der Datenbank vor der Umstellung auf Konten bleibt als `sicherung/vor-stufe-1-anmeldung.db` liegen; auch der alte Dienst kommt mit der umgestellten Datenbank zurecht.

**Aufheben:** diese drei Dateien einmal an einen sicheren Ort kopieren, sie liegen in keiner Sicherung:

| Datei | Geht sie verloren |
| --- | --- |
| `/etc/orange-anmeldung/zertifikat.pem`, `schluessel.pem` | brauchen alle eine neu gebaute App. Das Zertifikat gilt zehn Jahre. |
| `/var/lib/orange-anmeldung/tagesschluessel` | gelten die zweiten Faktoren aller Konten nicht mehr. Der Dienst startet dann absichtlich nicht, solange es solche Konten gibt. Ohne Kopie: neue Datei mit `openssl rand -hex 32` anlegen (Besitzer `orange-anmeldung`, Rechte 600); die Betroffenen melden sich mit ihrem Wiederherstellungscode an. |

**Entfernen:**

```bash
sudo bash einrichten.sh entfernen               # Daten und Zertifikat bleiben
sudo bash einrichten.sh entfernen --mit-daten   # alles weg, auch die Sicherungen
```

## Die App anschließen

Wo der Dienst ist und welches Zertifikat er hat, wird beim Bauen fest in die App eingebaut. Auf dem Server die Datei dafür erzeugen, mit der Adresse, unter der er von außen erreichbar ist:

```bash
orange-admin appdatei 203.0.113.7 > anmeldung.json
```

Die Datei auf den Bau-PC kopieren (`scp`), dort in PowerShell:

```powershell
$env:ORANGE_LOGIN_CONFIG = 'D:\Pfad\anmeldung.json'
pwsh -File test\bauen.ps1 -Weitergabe
```

| Fassung | Gebaut mit | Anmeldung |
| --- | --- | --- |
| zum Weitergeben | `bauen.ps1 -Weitergabe` | immer nötig, keine Datei schaltet sie ab. Ohne `ORANGE_LOGIN_CONFIG` bricht der Bau ab. |
| für den Besitzer | `bauen.ps1` | keine, auch wenn die Variable gesetzt ist. Nicht weitergeben. |
| Debug, für Tests | `cargo build` | nur, wenn `anmeldung.json` neben der exe oder im Datenordner liegt |

Beide fertigen Fassungen liegen danach an derselben Stelle, `target\release\orange.exe`. Die letzte Zeile der Ausgabe nennt, welche es ist.

| Feld | Bedeutung |
| --- | --- |
| `host`, `port` | wohin die App sich verbindet |
| `name` | Name im Zertifikat, immer `orange-anmeldung` |
| `cert` | `zertifikat.pem` als Text, das einzige, dem die App traut. Nie `schluessel.pem`. |

- In der Datei steht nichts Geheimes.
- Zieht der Dienst um oder bekommt er ein neues Zertifikat, brauchen alle eine neu gebaute App. Ändert sich nur die Adresse, bleiben sie angemeldet; nach einem neuen Zertifikat gibt jeder seinen Code noch einmal ein.
- Wer das Programm selbst verändert, kommt an der Anmeldung vorbei. Dagegen hilft auch das Einbauen nicht.
- Auf jedem PC liegt die Sitzung in den Windows-Anmeldeinformationen unter „Orange: Anmeldung“. Als Gerätename steht in `geraete liste` eine zufällige Kennung wie `PC-3F…`, nicht der Name des PCs.

## Anmelden mit Discord

Freiwillig. Ohne diese Schritte zeigt die App den Knopf nicht.

1. <https://discord.com/developers/applications> öffnen, mit dem eigenen Discord-Konto anmelden, **New Application**, Name `Orange` (den sehen die Nutzer beim Anmelden), **Create**.
2. Links **OAuth2** öffnen. Unter **Redirects** auf **Add Redirect** und nacheinander genau diese drei Adressen eintragen, dann **Save Changes**:
   ```
   http://127.0.0.1:47821/discord
   http://127.0.0.1:47822/discord
   http://127.0.0.1:47823/discord
   ```
3. **Public Client** bleibt aus. Ein Bot, Rechte (Scopes) oder ein Einladungslink sind nicht nötig, der **OAuth2 URL Generator** auch nicht.
4. Auf derselben Seite unter **Client Information** die **Client ID** kopieren, dann **Reset Secret** und das **Client Secret** kopieren. Discord zeigt es nur dieses eine Mal.
5. Auf dem Server:
   ```
   $ orange-admin discord einrichten
   Client ID: 123456789012345678
   Client Secret (wird nicht angezeigt):
   Discord ist eingerichtet und gilt sofort, ohne Neustart.
   ```
   Beim Einfügen des Secrets erscheint nichts, das ist richtig so. Nie in einen Chat oder in die App kopieren: Es steht nur in `/etc/orange-anmeldung/discord.json`, lesbar für root und den Dienst.
6. In Orange einmal „Mit Discord anmelden“ ausprobieren. Kommt „nicht geklappt“ und im Protokoll `v2/discord/login: discord_failed`: Secret oder Adressen stimmen nicht, oder der Server kommt nicht ins Netz (`curl -sI https://discord.com`; ausgehend braucht er HTTPS und DNS).

Neues Secret: Schritt 4 und 5 wiederholen. Abschalten: `orange-admin discord aus`; wer nur Discord hat, kommt dann mit dem Wiederherstellungscode hinein.

## Verwalten

| Befehl | Wirkung |
| --- | --- |
| `orange-admin einladung neu "Max" --bis 31.12.2027` | Einladung anlegen, Code anzeigen (nur dieses eine Mal) |
| `orange-admin einladung neu "Max" --tage 90 --geraete 3` | ebenso: 90 Tage ab heute, drei Geräte statt zwei |
| `orange-admin einladung liste` | alle Einladungen mit Status, Ablauf, Geräten |
| `orange-admin einladung verlaengern "Max" --tage 90` | gilt bis heute in 90 Tagen, auch mit `--bis` |
| `orange-admin einladung sperren "Max"` | sperren; zurück mit `--aufheben` |
| `orange-admin geraete liste "Max"` | Geräte, wann angemeldet, wann zuletzt gesehen |
| `orange-admin geraete abmelden "Max" "PC"` | ein Gerät abmelden, alle mit `--alle` |
| `orange-admin tagescode` | heutigen Tagescode anzeigen |
| `orange-admin tagescode aus` / `an` | abschalten, einschalten (anfangs ist er an) |
| `orange-admin konto liste` | alle Konten mit Einladung, Geräten, Größe |
| `orange-admin konto info NAME` | ein Konto genauer |
| `orange-admin konto sperren NAME` | sperrt seine Einladung; zurück mit `--aufheben` |
| `orange-admin konto passwort-ruecksetzen NAME` | zeigt einen neuen Wiederherstellungscode. Passwort, Discord, zweiter Faktor und alle Geräte gelten nicht mehr. |
| `orange-admin konto loeschen NAME` | Konto, Sync-Daten und geteilte Skins sofort weg |
| `orange-admin geteilt liste` / `loeschen CODE` | geteilte Skins ansehen, löschen |
| `orange-admin discord einrichten` / `aus` | siehe oben |
| `orange-admin version neueste 1.4.0` | Hinweis in älteren Fassungen der App |
| `orange-admin version mindestens 1.3.0` | ältere Fassungen starten den Bot nicht mehr. Nur bis `neueste`; `aus` nimmt es zurück. |
| `orange-admin berichte liste` | Fehlerberichte aus der App, der neueste zuerst |
| `orange-admin berichte zeigen NR` / `loeschen NR` | einen lesen, löschen |
| `orange-admin update einspielen DATEI` | neue Fassung der App verteilen, siehe unten |
| `orange-admin update zeigen` / `zurueckziehen` | was gerade verteilt wird, nicht mehr verteilen |
| `orange-admin zurueckspielen DATEI` | Sicherung zurückspielen |
| `orange-admin uebersicht` | Zahlen, letzte Sicherung |
| `orange-admin sichern` | sofort sichern |
| `orange-admin appdatei ADRESSE` | `anmeldung.json` zum Bauen der App ausgeben |

- Der letzte Tag einer Einladung zählt ganz, bis Mitternacht in Wien.
- Sperren, Abmelden und Abschalten wirken, sobald die App das nächste Mal nachfragt, also nach etwa sechs Stunden. Ein PC ohne Netz läuft bis zu seinem „gültig bis“ weiter.
- Jede Einladung kann ein Konto anlegen, danach meldet ihr Code allein niemanden mehr an. Wird das Konto gelöscht, ist der Code wieder frei: Wer ihn kennt, kann ein neues anlegen. Soll das nicht gehen: sperren.
- Wer das Passwort vergessen und den Wiederherstellungscode nicht mehr hat, braucht `konto passwort-ruecksetzen`. Den Code nur an jemanden geben, den man sicher kennt.
- Ein abgemeldetes Gerät kann sich mit dem Code oder dem Konto neu anmelden. Soll das nicht gehen: sperren.
- Meldet sich ein Gerät mit einem Namen an, den es in dieser Einladung schon gibt, ersetzt es das alte. So kostet eine Neuinstallation keinen Platz.

```bash
systemctl status orange-anmeldung       # läuft er?
journalctl -u orange-anmeldung -f       # Protokoll
systemctl list-timers orange-sicherung  # nächste Sicherung
```

## Das Spielmodell schützen

In einer weitergegebenen Fassung liegt **kein** Spielmodell (`test/paket.ps1` lässt es weg). Stattdessen holt die App es beim Botstart beim Dienst, über die eigene abgesicherte Sitzung des Kontos, und nur in den Arbeitsspeicher — auf der Platte des Nutzers steht es nie im Klartext. Ohne Netz spielt die App noch zehn Tage aus einem Zwischenspeicher, der mit einem Schlüssel pro Konto verschlüsselt ist und den Rechner des Nutzers nicht verlässt; danach muss sie den Dienst wieder erreichen. Ein gesperrtes Konto bekommt das Modell nicht mehr.

Das schützt nicht gegen jemanden, der das Modell aus dem laufenden Speicher ausliest — zum Spielen muss es dort entschlüsselt liegen. Es schützt gegen das einfache Kopieren der Datei und gegen einen weitergegebenen Zugang.

Modelle legt der Besitzer auf dem Server ab:

| Befehl | Wirkung |
| --- | --- |
| `orange-admin modell hinzufuegen DATEI.pt [--name N] [--pro]` | legt ein Modell ab (oder ersetzt es). Mit `--pro` bekommt es nur ein Pro-Konto. |
| `orange-admin modell liste` | zeigt alle Modelle und die Pro-Konten |
| `orange-admin modell pro KONTO [--aufheben]` | führt ein Konto als Pro oder hebt das auf |
| `orange-admin modell entfernen NAME` | löscht ein Modell |

Der Name ist der Dateiname ohne `.pt` und muss zu dem passen, den die App anfragt (der Name des Checkpoints in den Einstellungen). Die Modelle liegen unter `/var/lib/orange-anmeldung/modelle/`, lesbar nur für den Dienst, und sind in keiner Sicherung.

## Neue Fassung der App verteilen

Die App nimmt nur an, was mit dem Schlüssel des Besitzers unterschrieben ist. Der Dienst hat ihn nicht, er prüft nur Aufbau, Größe (bis 200 MB) und Prüfsumme. Wer den Server übernimmt, kann Updates also zurückhalten, aber kein fremdes Programm verteilen.

**Einmal vorher**, auf dem Bau-PC: `python test/update.py exportieren DATEI`. Das sichert Haupt- und Ersatzschlüssel mit einem Passwort, am besten auf einen USB-Stick, nie auf den Server. Ohne diese Datei bekommt nach einem Defekt des PCs keine verteilte App je wieder ein Update.

**Jedes Mal:**

1. In `app/src-tauri/Cargo.toml` und `tauri.conf.json` dieselbe höhere Version eintragen.
2. Bauen wie oben: `pwsh -File test/bauen.ps1 -Weitergabe`
3. `python test/update.py signieren` prüft die exe und macht daraus `updates/orange-1.4.0.update`.
4. Diese Datei auf den Server kopieren (`scp`) und dort einspielen, über die Standardeingabe, weil der Dienst fremde Ordner nicht lesen darf:

```bash
orange-admin update einspielen - < orange-1.4.0.update
```

- Die Version gilt danach als `neueste`. Die Apps sehen sie nach spätestens sechs Stunden unter Einstellungen, App. Geladen wird erst nach einem Klick auf „Aktualisieren“, eingesetzt nie, solange der Bot läuft.
- Zurück auf eine ältere Version geht nicht, einen Fehler behebt nur eine höhere. Startet eine neue Fassung bei jemandem nicht, nimmt die App von selbst wieder die alte.
- Wer eine Fassung ohne diese Funktion hat, braucht die erste mit ihr noch von Hand.
- Die tägliche Sicherung enthält das Update nicht. Es lässt sich jederzeit neu einspielen.

**Hauptschlüssel gestohlen oder verloren:** In jeder App steckt auch ein Ersatzschlüssel, dessen geheimer Teil nur in der Datei von `exportieren` liegt.

1. `python test/update.py neuer-hauptschluessel`, dann Version erhöhen und bauen.
2. `python test/update.py signieren --ersatz DATEI` und einspielen. Jede App, die dieses Update sieht, nimmt vom alten Schlüssel nie wieder etwas an.
3. `python test/update.py exportieren NEUE_DATEI --ersatz DATEI`
4. Solange es Apps mit dem alten Schlüssel gibt, weiter mit `--ersatz` signieren.

## Sichern und zurückspielen

Täglich um 03:30 Uhr (Zeit des Servers) entstehen in `/var/lib/orange-anmeldung/sicherung`:

- `anmeldung-JJJJ-MM-TT.db`: Einladungen, Konten, Geräte. Die letzten 14 bleiben.
- `sync-JJJJ-MM-TT.db`: Sync-Daten und geteilte Skins. Die letzten zwei bleiben.

Sie liegen auf demselben Server, also ab und zu eine herunterkopieren. Zurückspielen, auch während der Dienst läuft:

```bash
orange-admin zurueckspielen /var/lib/orange-anmeldung/sicherung/anmeldung-2027-01-30.db
```

Die Dateien nicht von Hand austauschen: Ein liegen gebliebenes Journal kann die Sicherung sonst wieder überschreiben. Danach gilt der alte Stand, also auch alte Passwörter, Sperren und Geräte; beides noch einmal durchsehen. Seitdem gelöschte Konten bleiben gelöscht. Sync-Daten von Konten, die in der Sicherung noch fehlen, bleiben 30 Tage liegen.

## Was gespeichert wird

- je Einladung: Name, SHA-256 des Codes, Ablauf, Zahl der Geräte, gesperrt oder nicht
- je Gerät: vom Nutzer vergebener Name, SHA-256 des Sitzungszeichens, angemeldet, zuletzt gesehen
- je Anmeldung mit Tagescode: SHA-256 des Sitzungszeichens und der Tag, eine Woche lang, kein Gerätename; dazu je Tag, wie viele Anmeldungen eine Adresse und ihr /24 hatten, gehasht mit `tagesschluessel`
- `bremsen.json`: gehashte Adressen, die gerade warten müssen, mit ihrer Restzeit (keine Adresse im Klartext)
- je Konto: Benutzername, Passwort als scrypt-Abdruck mit eigenem Salz, SHA-256 des Wiederherstellungscodes, wann angelegt; wenn benutzt, Nummer und Anzeigename aus Discord und das Geheimnis des zweiten Faktors (verschlüsselt mit `tagesschluessel`)
- wenn eingeschaltet: die Sync-Dokumente und geteilten Skins, lesbar für den Besitzer des Servers
- je Fehlerbericht: der Text, von welcher Einladung, wann. Höchstens 5 am Tag je Einladung und 500 insgesamt, nach 60 Tagen oder mit dem Konto weg. Er liegt in `sync.db`.
- `update`: die Datei der neuesten App
- `geloescht`: zufällige Kennungen gelöschter Konten mit Datum, damit eine Sicherung sie nicht zurückholt

Codes, Passwörter und Sitzungszeichen stehen nirgends im Klartext. Zugriffstoken von Discord werden sofort nach der Frage nach dem Namen widerrufen und nie gespeichert. Der Tagescode wird aus dem Datum und einem geheimen Schlüssel (`tagesschluessel`) berechnet. IP-Adressen stehen nur für die Bremsen im Arbeitsspeicher, höchstens etwa eine Stunde. Das Protokoll nennt nur Anfrage und Ergebnis, etwa `redeem: bad_code`.

Löschen wirkt sofort und überschreibt die Daten auch in der Datei. In den Sicherungen stehen sie noch bis zu 14 Tage, Sync-Daten zwei.

## Schnittstelle

`https://ADRESSE:8443/v1/…` und `/v2/…`, Anfragen und Antworten in JSON (UTF-8). Eine Verbindung je Anfrage.

**Zertifikat.** `zertifikat.pem` ist in die App eingebaut und dort das einzige Stammzertifikat; als Servername gilt `orange-anmeldung`. Passt beides nicht, sendet die App nichts.

**Regeln für Anfragen.** `Content-Length` ist Pflicht, `chunked` geht nicht. Der Körper hat höchstens 4096 Bytes, nur bei `sync/put` und `share/put` 3 MB und bei `report` 100 KB. Unbekannte Felder werden übergangen.

### `POST /v1/redeem`: Code einlösen

| Feld der Anfrage | Art | Bedeutung |
| --- | --- | --- |
| `code` | Text | Einladung (16 Zeichen) oder Tagescode (12). Groß- und Kleinschreibung, Leerzeichen und Striche sind egal. |
| `device` | Text | Name dieses PCs, 1 bis 40 druckbare Zeichen. Auch beim Tagescode nötig, dort wird er nicht gespeichert. |

| Feld der Antwort (200) | Art | Bedeutung |
| --- | --- | --- |
| `session` | Text | Sitzungszeichen, 43 Zeichen. Geheim halten, nicht ins Protokoll. |
| `kind` | Text | `invite` oder `daily`; bei `renew` auch `account` |
| `valid_until` | Ganzzahl | Unix-Sekunden (UTC): Bis dahin darf die App ohne Nachfrage laufen. Einladung: jetzt + 3 Tage, höchstens bis zu ihrem Ablauf. Tagescode: nächste Mitternacht in Wien. |
| `server_time` | Ganzzahl | Uhr des Servers in Unix-Sekunden. `valid_until - server_time` ist die Restzeit, auch wenn die Uhr des PCs falsch geht. |

```json
{"code": "DDXD-9997-M7CP-NCFW", "device": "Wohnzimmer"}
{"session": "q0V…", "kind": "invite", "valid_until": 1800270000, "server_time": 1800010800}
```

Fehler: `bad_code`, `expired`, `revoked`, `too_many_devices`, `daily_off`, `use_account`

### `POST /v1/renew`: gilt die Anmeldung noch?

Etwa alle sechs Stunden und beim Start.

| Feld der Anfrage | Art | Bedeutung |
| --- | --- | --- |
| `session` | Text | Sitzungszeichen aus `redeem` |

Antwort (200): `kind`, `valid_until`, `server_time` wie oben, ohne `session`; das Zeichen bleibt dasselbe.

Fehler: `bad_session`, `expired`, `revoked`, `daily_off`

### `POST /v1/logout`: abmelden

Anfrage: `session` wie bei `renew`. Antwort (200): `{"ok": true}`, auch wenn die Sitzung schon weg war. Der Platz des Geräts ist danach frei.

Fehler: `bad_session`, nur wenn `session` andere Zeichen als ASCII enthält

### `GET /v1/health`: läuft der Dienst?

Antwort (200): `{"ok": true}`

### Konten, Sync, Teilen: `POST /v2/…`

Die Wege mit Anfrage und Antwort stehen in `design/konten.md`. Hier, was dort offen ist.

**Anmelden**
- `register`: genau eines von `code` und `session`, genau eines von `password` und `ticket`; `null` zählt als nicht da. Geräte, die nur den Code hatten, bleiben angemeldet (`kind` `invite`), kommen aber an nichts vom Konto. Sie belegen einen Platz und stehen in `devices`.
- `expired`, `revoked`, `too_many_devices` und `totp_needed` kommen erst nach dem richtigen Passwort, `name_taken` erst nach einer gültigen Einladung.
- `recover`: falscher Name und falscher Code sind beide `bad_code`. Meldet alle Geräte ab, auch die nur mit Code, löst Discord und schaltet den zweiten Faktor aus.
- `discord/login`: `ticket` gilt 10 Minuten und nur für dasselbe `device`. Es liegt auch `bad_totp` bei; nach fünf falschen Codes ist es weg.

**Mit Sitzung**
- `bad_session`: Sitzung unbekannt. `use_account`: Sitzung gilt, gehört aber zu keinem Konto.
- Falsches Passwort: `bad_login`. Konten ohne Passwort schicken bei `password`, `delete`, `totp/start`, `totp/off` und `recovery` stattdessen ein `ticket` aus `discord/confirm`, sonst `need_confirm`. Es gilt fünf Minuten, einmal und nur in derselben Sitzung.
- `discord/unlink` verlangt `password`.
- `discord/link` verlangt `password`, wenn das Konto eines hat. Ein Konto ohne Passwort kann sein Discord nicht gegen ein anderes tauschen (`need_password`). Gehört das Discord schon einem anderen Konto: `discord_failed`.
- `delete` und `discord/confirm` gehen auch mit abgelaufener oder gesperrter Einladung.

**Sync und Teilen**
- Bei `sync/put` und `share/put` steht die Sitzung nur in der Kopfzeile `Authorization: Bearer …`.
- `v` steigt je Konto, nicht je Dokument, und kommt nie zweimal vor. Gelöschte behalten ihres; der Dienst merkt sich die letzten 200. Wer eines neu anlegt, schickt es als `base`.
- `sync/get` liefert für Gelöschte `"data": null`, Unbekannte fehlen. Wird ein Dokument gerade überschrieben, bricht die Antwort ab; noch einmal fragen.
- Namen: `settings`, `plans`, `matches:JJJJ-MM:KONTO`, `skin:ID`; hinten höchstens 40 Zeichen aus `A-Za-z0-9_-`.
- `share/list` antwortet `{"skins": […]}`. Derselbe Skin noch einmal gibt denselben Code. `loads` zählt nur andere.
- Je Konto eine große Anfrage zugleich, sonst `slow_down` mit `Retry-After: 2`.

### Fehler

Immer `{"error": "KENNUNG"}`, bei `conflict` dazu `v`, bei `totp_needed` und `bad_totp` von `discord/login` dazu `ticket`.

| Kennung | HTTP | Bedeutung | Was die App tut |
| --- | --- | --- | --- |
| `bad_code` | 403 | Code falsch | neu eingeben lassen |
| `expired` | 403 | Einladung abgelaufen, oder Tagescode von gestern | Anmeldung zeigen |
| `revoked` | 403 | Einladung gesperrt | Anmeldung zeigen |
| `too_many_devices` | 403 | alle Plätze der Einladung belegt, oder zu viele Anmeldungen mit dem heutigen Tagescode | auf einem anderen PC abmelden |
| `daily_off` | 403 | Tagescode zurzeit abgeschaltet | Anmeldung zeigen |
| `bad_session` | 403 | Sitzung unbekannt: abgemeldet oder ersetzt | Sitzung verwerfen, Anmeldung zeigen |
| `use_account` | 403 | Einladung hat schon ein Konto, oder die Sitzung gehört zu keinem | mit dem Konto anmelden |
| `bad_login` | 403 | Name oder Passwort falsch | neu eingeben lassen |
| `totp_needed`, `bad_totp` | 403 | Code des zweiten Faktors fehlt oder ist falsch | danach fragen |
| `bad_ticket` | 403 | Ticket unbekannt, abgelaufen, verbraucht | bei Discord neu beginnen |
| `invite_used` | 403 | diese Einladung hat schon ein Konto | anmelden statt anlegen |
| `name_taken` | 409 | Benutzername vergeben | anderen wählen |
| `bad_name`, `weak_password` | 400 | Benutzername oder Passwort nach den Regeln nicht möglich | anderen wählen |
| `need_password` | 403 | das geht nur mit dem Passwort | danach fragen, oder erst eines setzen lassen |
| `need_confirm` | 403 | Konto ohne Passwort: erst bei Discord bestätigen | `discord/confirm`, dann noch einmal |
| `discord_off`, `discord_failed` | 403 | Discord nicht eingerichtet, hat abgelehnt oder antwortet nicht | anders anmelden |
| `conflict` | 409 | das Dokument hat inzwischen eine andere Nummer `v` | holen, zusammenführen, neu schicken |
| `quota` | 403 | zu viele Dokumente, Skins oder Bytes, oder der Server ist voll | melden |
| `slow_down` | 429 | zu viele Versuche; Kopfzeile `Retry-After` nennt die Sekunden | warten |
| `bad_request` | 400 | Anfrage unverständlich, Feld fehlt oder passt nicht | Fehler in der App |
| `not_found` | 404 | diesen Weg gibt es nicht | Fehler in der App |
| `too_large` | 413 | Körper oder Dokument zu groß | Fehler in der App |
| `server_error` | 500 | Fehler im Dienst, Ursache im Protokoll | später noch einmal |

Bei `renew` beenden nur `bad_session`, `expired`, `revoked` und `daily_off` die Anmeldung. Bei allem anderen, auch ohne Netz, gilt weiter das letzte `valid_until`. Nach `expired`, `revoked` und `daily_off` darf die App das Zeichen behalten: Verlängert der Besitzer die Einladung, hebt er die Sperre auf oder schaltet er den Tagescode am selben Tag wieder ein, gilt es wieder.

**Grenzen je Adresse:** 10 falsche Codes oder Passwörter in 15 Minuten, danach nimmt der Dienst von dort keine Anmeldung mehr an, bestehende Sitzungen laufen weiter. 20 gelungene Anmeldungen in 15 Minuten. 60 Anfragen je Minute, bei `sync/`, `share/` und `account` 300. 20 Fragen an Discord in 15 Minuten. 4 Verbindungen zugleich, 200 insgesamt, 400 neue je Minute, davon höchstens 300 neue je Sekunde insgesamt; weitere schließt der Dienst ohne Antwort, ebenso Verbindungen nach 10 Sekunden Stille oder 20 Sekunden insgesamt (Großes: 120). Höchstens 100 Verbindungen dürfen zugleich auf ihre Anfrage warten; kommt eine weitere, weicht die älteste. Mit dem Tagescode gehen höchstens 2000 Anmeldungen am Tag, davon je Adresse höchstens 40 und je /24 höchstens 200; danach `slow_down` bis Mitternacht. Welche Adressen gerade gesperrt sind, merkt sich der Dienst gehasht in `bremsen.json`, ein Neustart hebt die Sperre also nicht auf; die Adresse selbst steht dort nicht.

**Grenzen je Konto:** nach 300 falschen Passwörtern in einer Stunde, egal woher, nur noch alle 1 bis 30 Sekunden ein Versuch, außer auf Geräten, die schon angemeldet sind. Der zweite Faktor wird nach 5 falschen Codes langsamer (bis 5 Minuten), die Passwortfrage in einer Sitzung nach 10. Sync: 2 MB je Dokument, 200 Dokumente, 20 MB. 20 geteilte Skins, 30 geholte in 15 Minuten.

**Grenzen insgesamt:** zwei Passwörter rechnen zugleich, 16 warten höchstens 5 Sekunden. Vier große Anfragen zugleich (ein Modell oder ein Sync-Dokument), sechs Downloads der App, 10 Modell-Downloads in der Stunde je Konto. Ein Modell wird in Stücken von 64 KB aus der Datei gelesen und nicht in den Speicher geladen; die Verbindung darf dabei so lange dauern, wie die Größe bei 32 KB/s braucht. 2 GB für Sync und Teilen, und 1 GB auf der Platte bleibt immer frei. Die Unit erlaubt 300 MB Arbeitsspeicher.

## Testen

```bash
python3 -m unittest -q
```

Dauert unter einer Minute, braucht `openssl` und läuft nur auf 127.0.0.1 mit Daten in einem Wegwerfordner. Unter Windows braucht Python das Paket `tzdata`.
