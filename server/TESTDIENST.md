# Testdienst

Der echte Dienst auf diesem PC, mit Wegwerfdaten und einem nachgemachten Discord. Kein Netz nötig.

| | |
| --- | --- |
| Dienst | `https://127.0.0.1:8453`, Schnittstelle wie in `design/konten.md` |
| Für die App | `.cache/tmp/testdienst/anmeldung.json` neben die Debug-exe oder in den Datenordner legen |
| Einladungen | `AAAA-CCCC-DDDD-EEEE` und `FFFF-GGGG-HHHH-JJJJ`, je 5 Geräte, ein Jahr |
| Tagescode | `python server/testdienst.py tagescode` |
| Discord | `http://127.0.0.1:8454`: Anmeldeseite `/oauth2/authorize`, API `/api/v10` |
| Client-ID | `100000000000000001`, kommt auch aus `info` |

## Starten

Er läuft schon (um 23:23 Uhr einmal mit leeren Daten neu gestartet, weil sich die Tabellen geändert haben; wer davor ein Konto hatte, legt es neu an). Nach einem Neustart des PCs oder wenn er weg ist, in PowerShell:

```powershell
cd 'D:\THE CLASHBOT PROJECT\Orange'
Start-Process python 'server\testdienst.py' -WindowStyle Hidden -RedirectStandardOutput .cache\tmp\testdienst\protokoll.txt -RedirectStandardError .cache\tmp\testdienst\fehler.txt
```

Beenden: `Get-NetTCPConnection -LocalPort 8453 -State Listen | % { Stop-Process -Id $_.OwningProcess }`

- `--frisch` leert alles, die beiden Einladungen sind wieder frei. Das Zertifikat bleibt. Vorher absprechen, falls noch jemand testet.
- `--streng` schaltet die echten Bremsen ein. Sonst sind sie fünfzigmal lockerer.
- Verwalten: `python server/testdienst.py admin einladung neu "C" --tage 30`, `… admin konto liste`, `… admin konto loeschen NAME`. Geht, während er läuft.
- Was angefragt wurde, steht in `.cache/tmp/testdienst/protokoll.txt`.

## Nachgemachtes Discord

Die Anmeldeseite leitet sofort mit `code` und `state` an `redirect_uri` zurück. Sie prüft `client_id`, `response_type=code`, `scope=identify`, `redirect_uri`, `code_challenge`, `code_challenge_method=S256` und `state`; fehlt etwas, nennt sie es. Wer sich anmeldet, bestimmt `&nutzer=NAME` im Link (Vorgabe `orangenbaum`), `&nutzer=ablehnen` bricht ab wie ein Klick auf „Abbrechen“ (`error=access_denied`).

## Genauer als `design/konten.md`

- **`discord/link` verlangt zusätzlich `password`, wenn das Konto eines hat**, sonst `need_password`. Sonst könnte jeder am offenen PC sein eigenes Discord anhängen und käme immer wieder hinein.
- **`discord/unlink` verlangt `password`**, sonst `need_password`.
- **Konten ohne Passwort** bestätigen `password`, `delete`, `totp/start`, `totp/off` und `recovery` mit `ticket` aus `discord/confirm` (statt `old`, `username` oder `password`). Fehlt es: `need_confirm`. Falsch, benutzt oder älter als 5 Minuten: `bad_ticket`. Meldet sich bei `discord/confirm` ein anderes Discord: `discord_failed`. Scheitert der Weg selbst (etwa `weak_password`), bleibt das Ticket gültig.
- **`recover` löst auch Discord**, aus demselben Grund.
- Die Sitzung steht bei `sync/put` und `share/put` nur in der Kopfzeile `Authorization: Bearer …`, sonst im Feld `session`.
- `share/list` antwortet `{"skins": […]}`.
- `use_account` kommt auch, wenn eine Sitzung zu keinem Konto gehört (Einladung oder Tagescode). Sie gilt weiter, nur nicht für diesen Weg. `bad_session` heißt wirklich: weg.
- Wer sich früher nur mit dem Code angemeldet hat, bleibt nach `register` auf seinen anderen PCs angemeldet (`kind` bleibt `invite`), kommt aber nicht an das Konto. Diese PCs stehen in `devices`.
- Falsches Passwort in einer Sitzung: `bad_login`. Falscher Name oder Code bei `recover`: `bad_code`. `need_password` kommt nur noch bei `discord/link` und `discord/unlink`.
- `discord/login` legt `ticket` auch bei `bad_totp` bei. Es gilt nur für dasselbe `device` und höchstens fünf falsche Codes, danach `bad_ticket`.
- `discord/link` mit einem Discord, das schon an einem anderen Konto hängt: `discord_failed`.
- `v` zählt je Konto, nicht je Dokument: Es wird immer größer, aber nicht in Einerschritten. Ein gelöschtes Dokument behält sein `v`; wer es neu anlegt, schickt dieses als `base`. `sync/get` liefert dafür `"data": null`, unbekannte Namen fehlen.
- Namen beim Sync: `matches:2026-12:KONTO` und `skin:ID`, hinten nur `A-Za-z0-9_-`, höchstens 40 Zeichen.
- Zu groß: `too_large` (413). Zu viele Dokumente, geteilte Skins oder Bytes: `quota` (403). `conflict` ist 409.
- `slow_down` nennt in `Retry-After` die Sekunden, auch bei großen Anfragen: je Konto nur eine zugleich, dann nach 2 Sekunden noch einmal.
- `share/put` nimmt `data` als Objekt (`{"orange":1,"skin":{…},"assets":{…}}`), nicht als Text. Derselbe Skin noch einmal gibt denselben Code.
