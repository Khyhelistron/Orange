# Prüfung der Texte und der Preisgabe, 25.12.2026

Gelesen: alle 574 Texte in `app/src/strings.json` (deutsche Spalte), ihre Stellen in `app/src` und `app/src-tauri/src`, die Entwürfe in `design/texte-neu*.json`, das gebaute `app/dist` (Stand 24.12.) und Dateinamen, einzelne Skripte und Testdaten. Die App wurde nicht gestartet. In `src-tauri/src` wird gerade gearbeitet, Zeilennummern dort können sich verschieben.

**Beim Einpflegen beachten:** `design/texte.py` überschreibt die sechs übrigen Sprachen mit Englisch, sobald sich Deutsch oder Englisch ändert und nur zwei Einträge dastehen. Wo nur das Deutsche kürzer wird, alle acht Einträge angeben.

## 1. Texte

### A Falsch, irreführend oder es fehlt etwas

| Schlüssel | jetzt | Vorschlag | Grund |
| --- | --- | --- | --- |
| `quiet` | Nachts keine Töne und Meldungen | Code anpassen, sonst: Nachts keine Meldungen | Stimmt nicht: `sound()` (`store.ts:91`) fragt die Nachtruhe nie ab, Töne spielen weiter. Meldungen, die Hilfe brauchen, kommen absichtlich trotzdem. |
| `hk_mini` | Klein oder groß | weg, bis es geht | Das Kürzel tut nichts: Rust schickt `mini` (`app.rs:328`), aber keine Stelle in `app/src` hört darauf. |
| `lim_low` | Nicht unter so viele Trophäen fallen | Aufhören unter so vielen Trophäen | Verspricht zu viel: Der Bot hört erst auf, wenn die Zahl schon unterschritten ist (`bot.rs`, `trophy_check`). |
| `ph_stopping` | Stoppt nach diesem Match | Stoppt gleich | Steht auch in der Lobby und bei der Suche, dann sogar als „Stoppt nach diesem Match, Match 4“. In `Match.tsx` und `Mini.tsx` während eines Matches `stops_after` nehmen, das hat den jetzigen Wortlaut. |
| `su_tr_why` | Orange legt dafür bei Supercell ein kostenloses Konto an, das nur Spielstände lesen kann. | Orange legt dafür ein kostenloses Konto bei Supercell an. Es kann nur Spielstände lesen. Abgefragt wird über den Dienst RoyaleAPI. | Schlüssel und Spieler-Tag gehen über `proxy.royaleapi.dev` (`trophies.rs:9`), davon steht nirgends etwas. |
| `ac_safe` | Das Passwort liegt danach in der Anmeldeinformationsverwaltung von Windows. | Orange denkt sich ein Passwort aus. Es liegt danach in der Anmeldeinformationsverwaltung von Windows. | Man hat keins eingegeben und fragt sich, welches gemeint ist. |
| `su_terms` | Damit stimmst du den Nutzungsbedingungen von MuMu Player zu. | Wortlaut lassen, „Nutzungsbedingungen“ verlinken wie bei `ac_agree` | Zustimmung zu etwas, das man hier nicht lesen kann. |
| `new_version` | Clash Royale wurde aktualisiert: {a} auf {b} | Clash Royale wurde aktualisiert. Vielleicht kommt der Bot damit noch nicht zurecht. | Der Bot hält deshalb an und bietet „Trotzdem starten“. Die Versionsnummern erklären das nicht. |
| `bk_lost` | Die Einstellungen waren beschädigt. Orange beginnt von vorn. | Die Einstellungen waren beschädigt und sind zurückgesetzt. Deine Matches sind noch da. | „Von vorn“ klingt, als wäre alles weg. Die Matches liegen in eigenen Dateien. |
| `keep_wins` | Die letzten 50 Siege behalten | Die letzten 50 Siege zusätzlich behalten | Sie zählen bei „Höchstens belegen“ nicht mit (`bot.rs:741` räumt ohne Größengrenze auf). Bei 30 MB je Match sind das bis zu 1,5 GB mehr. |
| `tg_matches` | Jedes Ergebnis senden | Ergebnisse senden | Direkt darunter steht „Nur besondere Ergebnisse“; „Jedes“ widerspricht dem. |
| `remote_exciting` | Nur besondere Ergebnisse | Nur besondere Matches | Schickt auch Hinweise während des Matches (`watch_over`, `watch_close`), nicht nur Ergebnisse. |
| `season` | Weihnachtslogo im Dezember | Weihnachtslogo | Es hängt bis zum 6. Januar (`Logo.tsx:16`). |
| `login_broken` | Die Anmeldung ist falsch eingerichtet. | Anmelden geht mit dieser Version nicht. Frag dort nach, woher du Orange hast. | Man selbst hat nichts eingerichtet und kann nichts tun. |

### B Unverständlich ohne Technikwissen

| Schlüssel | jetzt | Vorschlag | Grund |
| --- | --- | --- | --- |
| `odd_silent`, `odd_taps`, `odd_slow` | In {n} der letzten 5 Matches hat der Bot am Ende nichts mehr gespielt. / {n} % der Tipps kommen im Spiel nicht an. / Der Bot spielt viel langsamer als sonst. | ein Text für alle drei: Der Bot spielt gerade schlechter als sonst. | Kennzahlen, mit denen man nichts anfangen kann; sie nennen außerdem die Schwächen des Bots (siehe Preisgabe 5). |
| `why_ended` | Bot unerwartet beendet (Code {n}), startet neu | Der Bot ist abgestürzt, startet neu | Die Nummer sagt niemandem etwas. |
| `why_silent` | Seit {n} Sekunden keine Reaktion, startet neu | Der Bot reagiert nicht, startet neu | Sekunden unnötig; unklar, wer nicht reagiert. |
| `why_unknown` | Unbekannter Bildschirm, Spiel startet neu | Das Spiel hängt fest, startet neu | „Unbekannter Bildschirm“ ist die Sicht des Bots. |
| `no_bot` | Orange ist nicht vollständig | Orange ist unvollständig. Lade es neu herunter. | Sagt nicht, was zu tun ist, und heißt anders als `su_broken` für dieselbe Sache. |
| `su_broken` | Das Programm ist unvollständig. Bitte lade Orange neu. | wie `no_bot` | „Neu laden“ klingt nach Seite aktualisieren. |
| `bad_key` | Der API-Schlüssel wird abgelehnt | Supercell lehnt den Zugang ab. Verbinde die Trophäen neu. | Meist hat Orange den Schlüssel selbst angelegt, der Nutzer kennt das Wort nicht. `undo_key` sagt schon „Zugang“. |
| `no_key` | Der API-Schlüssel fehlt | Verbinde zuerst die Trophäen. | wie `bad_key` |
| `api_error` | Der Server antwortet mit Fehler {n} | Supercell antwortet gerade nicht richtig. Versuch es später. | Welcher Server? Welcher Fehler? |
| `no_net` | Keine Verbindung zum Server | Supercell ist nicht erreichbar | Welcher Server? Wird nur für Trophäen und Supercell-Konto benutzt. |
| `no_picture` | Kein Bild seit {s} s | Stand von vor {s} s | Erklärt, warum die Zahlen blass sind, ohne dass man an ein fehlendes Bild denkt. |
| `acc_key_hint` | Von developer.clashroyale.com, mit der IP 45.79.218.79 | Von developer.clashroyale.com. Erlaubte IP-Adresse: 45.79.218.79 | „Mit der IP“ lässt offen, wo sie hingehört. |
| `battery` / `heat` | Pause unter Akkustand / Pause ab Temperatur | Pause bei Akku unter / Pause bei Temperatur ab | Liest sich zusammen mit dem Wert rechts sonst nicht als Satz. |
| `login_daily_off` | Der Tagescode ist zurzeit abgeschaltet. | Dieser Code gilt gerade nicht. | „Tagescode“ kennt nur der Betreiber. |
| `login_revoked` | Diese Einladung ist gesperrt. | Dieser Code ist gesperrt. | Überall sonst heißt es „Code“. |
| `dc_account` | Nummer oder Name des Kontos, oder all | Name oder Nummer des Kontos, all für alle | „all“ steht unerklärt da. |

### C Gleiche Sache, mehrere Wörter

| Schlüssel | jetzt | Vorschlag | Grund |
| --- | --- | --- | --- |
| `su_s1`, `su_load`, `su_install`, `su_android`, `su_no_android`, `su_show`, `su_follow`, `no_emulator` | Emulator / Android-Emulator / Android / Android-Fenster / MuMu | überall MuMu: „MuMu“, „MuMu wird geladen“, „MuMu wird installiert“, „MuMu startet“, „MuMu antwortet nicht“ (auch für `no_emulator`), „MuMu zeigen“, „Folge den Schritten in MuMu“ | Fünf Namen für ein Fenster. „MuMu“ steht im Fenster selbst, in den Einstellungen und in der Installation. Einmal erklären: `su_load` „MuMu wird geladen, darin läuft Clash Royale“. |
| `pl_title`, `pl_add`, `pl_bad`, `bk_presets` | Preset / Preset sichern / Das ist kein Preset für Orange. / Eigene Vorlagen | Vorlage / Vorlage speichern / Das ist keine Vorlage für Orange. / Eigene Vorlagen | Eine Sache, zwei Wörter. Dazu der feste Name „Preset“ in `Plans.tsx` (`planFrom`). |
| `sk_file`, `sk_saved_file` | Als Datei sichern / Datei gesichert | Als Datei speichern / Datei gespeichert | Videos werden „gespeichert“. „Sichern“ nur für die Sicherung der Einstellungen. |
| `tag_lobby` | Das Spiel zeigt seine Startseite nicht. Öffne sie und versuch es noch einmal. | Öffne im Spiel die Lobby und versuch es noch einmal. | Heißt sonst „Lobby“ (`ph_lobby`); „Startseite“ ist in Orange eine eigene Seite. |
| `g_phone`, `power` | Handy / Echtes Handy schonen | Wenn du auf einem Handy spielst / Handy schonen | Der Reiter `set_phone` heißt auch „Handy“ und meint Telegram und Discord. |
| `su_row` (nur als Zeile, `Settings.tsx:31`) | Einrichtung prüfen [Prüfen] | Einrichtung [Prüfen] | Doppelt. Als Knopf an den anderen Stellen bleibt „Einrichtung prüfen“. |
| `su_say_yes`, `su_help`, `su_tap`, `dc_step1`, `dc_step2`, `pair_tg` und andere | Klicke, Tippe / klick, tipp | überall Klicke, Tippe | Uneinheitlich, zum Teil in derselben Anleitung. |
| Punkt am Ende | „Die Datei konnte nicht gespeichert werden“ / „Das Video konnte nicht gespeichert werden.“ | ganze Sätze mit Punkt, Stichworte ohne | Ohne Punkt sind bisher: `already_running`, `start_failed`, `no_emulator`, `no_account`, `not_saved`, `bad_tag`, `plan_mumu`, `schedule_off`. |
| `title` der Kopfzeile, `Head.tsx:23` | Strg+1, daneben „Strg + K“ (`Settings.tsx`) | Strg + 1, mit `t("key_ctrl")` | Zwei Schreibweisen; außer Deutsch fest „Ctrl“. |

### D Kürzer oder weg

| Schlüssel | jetzt | Vorschlag | Grund |
| --- | --- | --- | --- |
| `first_picture` | Wartet auf das erste Bild | weg | Darüber steht groß „Im Match“. Sagt nur, dass der Bot Bilder auswertet. |
| `tag_none`, `tag_unsure` | Im Profil war kein Spieler-Tag zu lesen. Trag ihn bitte selbst ein. / Der Spieler-Tag war nicht sicher zu lesen. Trag ihn bitte selbst ein. | ein Text: Das hat nicht geklappt. Trag den Spieler-Tag bitte selbst ein. | Der Unterschied hilft nicht, zu tun ist dasselbe. |
| `deck_take` | Hog 2.6 einsetzen | Richtiges Deck einsetzen | Passt zu „ein anderes Deck gewählt“ und ist ohne Spielerjargon verständlich. |
| `watch_over`, `watch_close` | Verlängerung, {a}:{b}. Jetzt zuschauen lohnt sich. / Es steht {a}:{b} und wird eng. Jetzt zuschauen lohnt sich. | Verlängerung, {a}:{b} / Es steht {a}:{b} und wird eng. | Wer die Nachricht eingeschaltet hat, weiß, warum sie kommt. |
| `tag_ok` | Spieler-Tag #{tag} ist eingetragen. | Spieler-Tag eingetragen | Der Tag steht im selben Augenblick im Feld daneben. |
| `ac_agree_first` | Setz bitte zuerst den Haken. | weg | Kann nicht erscheinen: Ohne Haken ist der Knopf gesperrt (`Account.tsx:51`). In `account.rs:168` genügt dann `ac_bad_mail`. |
| `su_waited` | Hier ging es lange nicht weiter. | Das hat zu lange gedauert. | Steht als große Überschrift über „Nochmal versuchen“. |
| `change`, `stored`, `tg_on_hint`, `no_python`, `not_a_bot`, `sk_load_hint`, `sk_pick_file`, `sk_shipped`, `sk_guard`, `sk_veil_hint`, `sk_ground_hint` | (elf Texte) | weg | Werden nirgends gezeigt. `no_python` steht noch in `Start.tsx:36` und `main.tsx:38`, Rust schickt es aber nicht mehr. |
| `pc_off`, `pc_stay`, `stays_on` | Der PC geht in {s} Sekunden aus. / Anlassen / Du bist noch da, der PC bleibt an. | bleiben, falls die Funktion noch kommt, sonst weg | Zurzeit unerreichbar: Keine Seite ruft `stop_after` auf, also schaltet nichts den PC aus. |

Noch offen: 306 Texte warten auf Übersetzung (`texte-offen.json`), in den sechs übrigen Sprachen steht dort Englisch.

## 2. Preisgabe

Nach Gewicht sortiert. Pfade ohne Zusatz: `app/src-tauri/src/`.

1. **Jede Aufnahme zeigt, was der Bot sieht.** `Programm/bot/vision/vision_runner.py:497` speichert nicht das Spielbild, sondern das Prüfbild aus `debug_overlay.py:10-31`: Rahmen um erkannte Figuren mit Name, Stufe, Leben und Konfidenz, erkannte Handkarten mit internen Nummern, Elixier, Takt („tick“), „FORCED“ und das Ziel des nächsten Tipps. An einem echten Bild geprüft (`test/daten/recordings/1/m1212_204327/204552_t003007.jpg`). Zu sehen in „Aufnahme ansehen“ (`app/src/Matches.tsx:143`), im gespeicherten Video (`video.rs:15` schneidet nur oben ab) und im Ordner „Aufnahmen“.
   *Behebung:* in der Fassung für Orange `cv2.resize(im, (540, 1170))` statt `DBG.draw(...)` schreiben. Alte Aufnahmen behalten die Rahmen.
2. **`trace.jsonl` und `summary.json` liegen bei jeder Aufnahme.** `bot.rs:718` verschiebt den ganzen Ordner, „Aufnahmen, Öffnen“ (`app.rs:795`) führt genau dorthin. Je Bild stehen darin Handkarten, erkannte Figuren, Aktionen, „forced“ und „lookahead“, in der Zusammenfassung alles aus Punkt 3.
   *Behebung:* beide vor dem Verschieben löschen. Was Orange braucht, steht dann schon in `verlauf.jsonl` (`bot.rs:715`).
3. **`instances/<Konto>/matches.jsonl` enthält Modellname und Kennzahlen.** Geschrieben in `vision_runner.py:294-298`: `model`, `plays`, `lookahead`, `vetoed`, `forced`, `elixir_mean`, `at_full`, `enemy_plays`, `enemy_spells`, `tap_retry`, `dup_skip`, `deck_cards_seen`.
   *Behebung:* weglassen. Orange liest nur `t`, `date`, `ticks`, `match_id`, Kronen, `tower_hp`, `result_source`, `frames`, `tap_ok`, `tap_fail`. Mindestens `CLASHBOT_MODEL_NAME` (`bot.rs:459`) auf einen neutralen Wert setzen.
4. **`settings.json` und die Tageskopien in `sicherung/` nennen das Modell.** `store.rs:101`: `"model": "2_6hog_expert/hog26-specialist2.pt"`, dazu `lookahead`, `stream`, `device`; `store.rs:108`: `unknown_limit`, `hang_s`, `max_per_hour`. Die drei letzten gehen mit `recovery` auch an die Seite und in die gespeicherte Sicherung (`backup.rs`, `SHARED`).
   *Behebung:* Werte aus `INTERNAL` nur schreiben, wenn sie vom Standard abweichen; bei `recovery` nur `enabled` weitergeben.
5. **Meldungen und Protokoll.** `events.rs:62-71`: „am Ende nichts mehr gespielt“, „{n} % der Tipps kommen nicht an“, gehen auch an Telegram, Discord und Windows. `bot.rs:704`: Code des Programms. `bot.rs:655`: „Unbekannter Bildschirm“ im Protokoll, bei jedem Mal eine Zeile. `bot.rs:692`: „Bot beendet, Code …“.
   *Behebung:* neue Texte wie oben; im Protokoll „Das Spiel zeigt etwas anderes“ und nur „Bot beendet“ mit dem Grund aus `error_kind`.
6. **Angaben, die Rust schickt und die Seite nie benutzt.** `emulator` und `bot.dir` (`app.rs:539-540`), `up`, `want`, `after`, `block.kind` (`bot.rs:1030-1040`), `full` = Zeiten mit vollem Elixier (`bot.rs:344`), `ticks` und `kept` je Match (`matches.rs:143`), `restarts` (`events.rs:50`). `deck_bad` (`bot.rs:1038`) nennt, wie viele Karten erkannt wurden; die Seite fragt nur, ob etwas falsch ist.
   *Behebung:* weglassen, `deck_bad` als Ja/Nein.
7. **Bilder im Programmordner.** `vision_runner.py:317` legt jeden unbekannten Bildschirm als Foto in `bot/vision/data/phone/unknown/` ab, auch von einer anderen App, ohne je aufzuräumen. Wer den Ordner weitergibt, gibt sie mit.
   *Behebung:* in der Fassung für Orange nicht speichern.
8. **Dateinamen.** `Programm/bot/Clashbot-Engine/checkpoints`: vier Dateien `hog26-…pt` und `General/checkpoint-step-00000460.pt`, benutzt wird eine. `Programm/bot/vision`: Trainings- und Prüfskripte. Beides steht schon in `design/schutz/pruefung-2512.md` (M7) und liegt weiter da. Der Task-Manager zeigt außerdem `vision_runner.py --stream` (`bot.rs:441-446`).
   *Behebung:* nur das benutzte Modell unter neutralem Namen mitgeben; den Standardnamen dann auch in `store.rs:101` und `live_config.py:20` ändern.
9. **`app/dist` und `Programm/Orange.exe` sind vom 24.12.** Darin stehen noch `lookahead`, `lookahead_hint` und `elixir_mean`, die im Quelltext der Seite schon fehlen.
   *Behebung:* vor der Weitergabe neu bauen.

**Sauber:** keine Quellkarten und keine eigenen Kommentare in `app/dist`; CSV; Live-Daten (Rust lässt nur Uhr, Elixier, Türme und Kronen durch, `bot.rs:620`); Fenstertitel; Name und Metadaten der Videodatei; Telegram und Discord bis auf die Texte unter 5 (Bilder dort sind echte Bildschirmfotos ohne Rahmen).

## 3. Ungeprüft

- Nichts in der laufenden App angesehen: Ob Texte passen oder umbrechen und ob `quiet`, `hk_mini`, `ph_stopping` sich so verhalten, folgt nur aus dem Code.
- `emulator.rs`, `installer.rs`, `login.rs`, `skins.rs`, `trophies.rs`, `battles.rs`, `guard.rs`, `hotkeys.rs`, `setup/account.rs` und `Skins.tsx` nur nach Texten und Protokollzeilen durchsucht, nicht ganz gelesen.
- Vom Bot (`Programm/bot`) nur die genannten Stellen; ob er noch anderswo Dateien ablegt, ist offen.
- Die sieben anderen Sprachen.
- „Etwa 30 MB je Match“ (`record_hint`) nicht nachgemessen; die 1,5 GB bei `keep_wins` beruhen darauf.
- Ein neuer Bau: `app/dist` und `Orange.exe` sind vom 24.12., das Ergebnis des heutigen Quelltexts gab es noch nicht.
