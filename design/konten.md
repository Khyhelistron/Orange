# Konten, Sync und Teilen: die Schnittstelle v2 (verbindlich)

Der Dienst (`server/`, Python 3.12, nur Standardbibliothek, SQLite) bekommt Nutzerkonten. `/v1` bleibt unverändert. Alles unter `POST /v2/…`, JSON, gleiche Regeln, Fehlerform `{"error": "KENNUNG"}` und Bremsen wie v1 (server/README.md). Zeiten sind Unix-Sekunden. Es gibt keine E-Mail-Adressen, also auch keinen Versand.

## Grundsätze
- **Nur mit Einladung.** Ein Konto hängt an genau einer Einladung; deren Ablauf, Sperre und Gerätezahl gelten weiter. Hat eine Einladung ein Konto, meldet ihr Code allein niemanden mehr an (`v1/redeem` → `use_account`). Der Tagescode bleibt als Gastzugang ohne Konto, Sync und Teilen.
- **Passwörter:** 10 bis 128 Zeichen, nicht der Benutzername, nicht in einer kleinen Liste der häufigsten. scrypt N=2^15, r=8, p=3, eigenes Salz, höchstens zwei Berechnungen zugleich (Speichergrenze des Dienstes 300 MB). Unbekannter Name rechnet genauso lange. Falsch gezählt wird je Adresse (10 in 15 Minuten) und je Konto; ein Konto wird nie ganz gesperrt, nur nach 300 Fehlern in der Stunde langsamer, und wer schon angemeldet ist, merkt nichts.
- **Benutzername:** 3 bis 20 Zeichen, a-z 0-9 _ -, ohne Groß/Klein-Unterschied.
- Sitzungen, Wiederherstellungscode und Tickets liegen nur als Abdruck in der Datenbank. Nichts davon ins Protokoll.
- `valid_until` wie bei v1: drei Tage ohne Netz, höchstens bis Ablauf der Einladung. `kind` ist `account`. Wer sich früher nur mit dem Code angemeldet hat, bleibt es (`kind` `invite`), belegt einen Platz und steht in `devices`, kommt aber an nichts vom Konto (`use_account`). `v1/renew` und `v1/logout` gelten auch für Kontositzungen.

## Anmelden
| Weg | Anfrage | Antwort |
| --- | --- | --- |
| `info` | `version` (der App) | `discord` (client_id oder null), `latest`, `minimum` (Versionen oder null) |
| `register` | genau eines von `code` (Einladung) und `session` (schon mit Einladung angemeldet), `username`, genau eines von `password` und `ticket`, `device` | wie `login`, dazu `recovery` (16 Zeichen, nur dieses eine Mal) |
| `login` | `username`, `password`, `device`, `totp` (nur wenn verlangt) | `session`, `kind`, `valid_until`, `server_time`, `username` |
| `recover` | `username`, `recovery`, `password` (neu), `device` | wie `login`, dazu neuer `recovery`; alle anderen Geräte abgemeldet, `totp` aus, Discord gelöst |
| `discord/login` | `code`, `verifier`, `redirect`, `device`, `totp`; oder `ticket`, `totp`, `device` | wie `login`; oder `{"ticket", "name"}` (10 min, nur für dieses `device`), wenn noch kein Konto daran hängt |

Fehler: `bad_login`, `totp_needed`, `bad_totp`, `bad_code`, `use_account`, `invite_used`, `name_taken`, `bad_name`, `weak_password`, `bad_ticket`, `discord_off`, `discord_failed`, `expired`, `revoked`, `too_many_devices`, `slow_down` (Sekunden in `Retry-After`). Falscher Name oder Code bei `recover`: beides `bad_code`. `use_account` heißt auch: Die Sitzung gilt, gehört aber zu keinem Konto; `bad_session`: Sie ist weg.
Wer bei `discord/login` `totp_needed` oder `bad_totp` bekommt, erhält dazu `ticket` (höchstens fünf falsche Codes) und schickt danach `ticket` und `totp` an `discord/login`, weil der Discord-Code nur einmal gilt.

**Discord:** OAuth2 mit PKCE (S256), nur `scope=identify`. Die App lauscht nur während der Anmeldung auf `http://127.0.0.1:47821/discord` (fest, so wird es im Portal eingetragen; belegt → 47822, 47823), prüft `state` und öffnet den Standardbrowser. Der Dienst tauscht den Code mit dem Client-Secret ein, das nur auf dem Server liegt (`/etc/orange-anmeldung/discord.json`, 640; `orange-admin discord einrichten` fragt danach, ohne Echo, und wirkt sofort). `redirect` muss genau eine der drei Adressen sein. Ohne Einrichtung ist `discord` null und die App zeigt den Knopf nicht. Testadresse über Startparameter `--discord-api`.

## Konto (alle mit `session`)
| Weg | Anfrage | Antwort |
| --- | --- | --- |
| `account` | | `username`, `discord` (Name oder null), `password` (bool), `totp` (bool), `created`, `until`, `devices` [{`id`,`name`,`since`,`seen`,`here`}], `max_devices`, `used`/`quota` (Bytes) |
| `discord/confirm` | `code`, `verifier`, `redirect` | `ticket` (5 min, einmal, nur in dieser Sitzung); ein anderes Discord als das am Konto: `discord_failed`. Geht auch mit abgelaufener oder gesperrter Einladung, damit `delete` möglich bleibt. |
| `password` | `old` ¹, `new` | `ok`; alle anderen Geräte abgemeldet |
| `devices/remove` | `id` oder `all_others: true` | `ok` |
| `discord/link` | `code`, `verifier`, `redirect`, `password` (wenn das Konto eines hat, sonst `need_password`) | `discord`; gehört es schon einem anderen Konto: `discord_failed` |
| `discord/unlink` | `password` | `ok`; ohne: `need_password` |
| `totp/start` | `password` ¹ | `secret`, `uri` (noch nicht an) |
| `totp/on` | `totp` | `ok` |
| `totp/off` | `password` ¹ | `ok` |
| `recovery` | `password` ¹ | neuer `recovery` |
| `delete` | `password` ¹ | `ok`; Konto, Sync-Daten, geteilte Skins und Berichte sofort weg, in den Sicherungen nach 14 Tagen. Geht auch mit abgelaufener oder gesperrter Einladung; sie ist danach wieder frei. |

¹ Hat das Konto kein Passwort, steht hier stattdessen `ticket` aus `discord/confirm`. Fehlt es: `need_confirm`; falsch, benutzt oder zu alt: `bad_ticket`. Falsches Passwort: `bad_login`. Ein Konto ohne Passwort kann sein Discord nicht gegen ein anderes tauschen (`need_password`).

## Sync (nur Konten, vom Nutzer eingeschaltet)
Dokumente mit Namen `settings`, `plans`, `matches:<jahr-monat>:<konto>`, `skin:<id>`; hinten höchstens 40 Zeichen aus `A-Za-z0-9_-`. Inhalt ist JSON, das der Dienst nicht deutet, nur auf Größe und Gültigkeit prüft.
| Weg | Anfrage | Antwort |
| --- | --- | --- |
| `sync/list` | | `docs` {name: {`v`, `size`, `deleted`}} |
| `sync/get` | `names` (höchstens 20) | `docs` {name: {`v`, `data`}}; Gelöschte mit `data` null, Unbekannte fehlen |
| `sync/put` | `name`, `base` (0 = neu), `data` (null = löschen) | `v`; sonst `conflict` mit `v` |
`v` steigt je Konto, nicht je Dokument, und kommt nie zweimal vor. Ein gelöschtes Dokument behält seines; wer es neu anlegt, schickt es als `base`.
Grenzen: 2 MB je Dokument (`too_large`), 200 Dokumente, 20 MB je Konto (beides `quota`). Anfragen bis 3 MB nur auf `sync/put` und `share/put` und erst, nachdem die Sitzung geprüft ist: Sie steht dort in der Kopfzeile `Authorization: Bearer …`. Höchstens vier große Anfragen zugleich, je Konto eine, sonst `slow_down` (2 Sekunden).

## Skins teilen
| Weg | Anfrage | Antwort |
| --- | --- | --- |
| `share/put` | `data` (Skin wie in der Weitergabe-Datei, als Objekt, bis 2 MB) | `code` (8 Zeichen); derselbe Skin noch einmal: derselbe Code |
| `share/get` | `code` | `data`, `by`; unbekannt oder Konto gesperrt: `bad_code` |
| `share/list` | | `skins` [{`code`, `name`, `created`, `loads`}], nur eigene |
| `share/remove` | `code` | `ok` |
Höchstens 20 je Konto (`quota`), 30 geholte in 15 Minuten. Der Besitzer kann mit `orange-admin geteilt …` ansehen und löschen. Die App prüft Geladenes so streng wie eine fremde Datei (`harmless` in `skin.ts`).

## Berichte und Updates
Mit der Sitzung einer Einladung oder eines Kontos, nicht mit dem Tagescode (`use_account`).
| Weg | Anfrage | Antwort |
| --- | --- | --- |
| `report` | `text` (ganze Anfrage bis 100 KB) | `ok`; mehr als 5 am Tag: `quota` |
| `update` | | `description`, `signature`; nichts eingespielt: `not_found` |
| `update/file` | leer, Sitzung in der Kopfzeile | das Programm selbst, kein JSON |

`signature` ist Ed25519 (Base64) über genau `description`, jede Zeile mit `\n` am Ende: `Orange-Update 1`, `Version: `, `Groesse: `, `SHA-256: `, `Datum: `, `Art: weitergabe`, `Sperrt: ` (`-` oder öffentliche Schlüssel, die nie mehr gelten; das darf nur der Ersatzschlüssel).

## Verwalten
`orange-admin konto liste | info NAME | sperren | passwort-ruecksetzen NAME` (gibt einen neuen Wiederherstellungscode aus; Passwort, Discord, zweiter Faktor und alle Geräte gelten nicht mehr) `| loeschen`, `discord einrichten | aus`, `version neueste X.Y.Z | mindestens X.Y.Z`, `geteilt liste | loeschen CODE`, `berichte liste | zeigen NR | loeschen NR`, `update einspielen DATEI | zurueckziehen | zeigen`, `zurueckspielen DATEI`.

## In der App
- Anmeldeseite: Benutzername und Passwort; darunter, falls eingerichtet, „Mit Discord anmelden“; „Konto erstellen“ (Einladung, Name, Passwort); „Passwort vergessen“; „Mit Code anmelden“ (Einladung ohne Konto oder Tagescode). Eine Sache je Ansicht, viel Platz, keine Erklärtexte.
- Einstellungen, Reiter „App“ oder eigener Reiter „Konto“: Name, Geräte mit Abmelden, Passwort, Discord, zweiter Faktor, Sync ein/aus, Konto löschen, Abmelden.
- Ist die App älter als `minimum`, sagt sie das und der Bot startet nicht; bei `latest` nur ein Hinweis in den Einstellungen. Nichts wird von selbst heruntergeladen.
- Zugangsschlüssel (Telegram, Discord-Bot, Supercell), Pfade, Handy-Kennungen und Spielerkürzel gehen nie in den Sync. Passwörter nie speichern und nie ins Protokoll.
- Die Fassung für den Besitzer (ohne Anmeldung) darf sich freiwillig anmelden, wenn `anmeldung.json` eingebaut ist (`BUILT_IN` mit `"required": false`); gesperrt wird sie nie.
