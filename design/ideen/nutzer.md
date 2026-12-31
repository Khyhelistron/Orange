# Zwölf Funktionen für Orange, aus Sicht des Nutzers

Stand 25.12.2026. Alle Zahlen kommen aus `nutzer.py` (selber Ordner, 7 Sekunden, liest nur). Grundlage sind `testdaten/matches.jsonl` mit 354 Zeilen und `testdaten/trace.jsonl` mit 155 494 Zeilen vom 10. bis 12.12.2026. Die App zählt davon 306 Matches ab 60 Sekunden, 305 haben einen Verlauf: 15 Siege, 258 Niederlagen, 33 Unentschieden. Bei nur 15 Siegen ist jede Rechnung, die Siege braucht, eine Probe und kein Beweis.

| Nr. | Funktion | Aufwand | Ergebnis mit den Testdaten |
| --- | --- | --- | --- |
| 1 | Siege bleiben | klein | trägt: von 8 Siegen einer Nacht sind morgens 6 Aufnahmen gelöscht |
| 2 | Echtes Ergebnis und dein Gegner | klein, dann mittel | trägt: 281 Matches endeten vor 2:55, kein einziges steht mit 3 Kronen da |
| 3 | Seit du weg warst | klein | trägt: findet unter 173 Matches den Sieg um 12:18 |
| 4 | Karten auf der Kurve | klein | trägt: 4057 Karten, jede mit Namen |
| 5 | Falsches Deck | klein | Warnung trägt: kein Fehlalarm in 28 Matches |
| 6 | Der ganze Tag in „Matches“ | klein | trägt: heute sind nur 13 % der Matches erreichbar |
| 7 | Orange merkt, wenn etwas nicht stimmt | mittel | trägt: meldet das Verstummen am 12.12. ab dem ersten Match des Abends |
| 8 | Warum der Bot stillstand | klein | Bedarf belegt: 4 Pausen, zu keiner ein Grund |
| 9 | Jetzt zuschauen | klein | trägt: etwa alle 71 Minuten ein spannendes Match |
| 10 | Match als kurzes Video | mittel | trägt: 21 Sekunden, etwa 10 MB |
| 11 | Handschrift des Bots | mittel | trägt: 85 % der Hog Rider kommen über rechts |
| 12 | Duell zweier Spielweisen | groß | trägt nur bei deutlichem Unterschied, sonst „noch offen“ |

**Was macht einer morgens zuerst?** Er will wissen, ob der Bot durchgelaufen ist, wie es lief und ob sich ein Match lohnt (1, 3, 8). **Was zeigt er Freunden?** Ein kurzes Video und das Spielfeld mit der Handschrift (10, 11). **Wann verliert er das Vertrauen?** Wenn dort „Sieg 1:0“ nach anderthalb Minuten steht, wenn der Bot stumm herumsteht oder wenn eine Pause keinen Grund hat (2, 5, 7, 8). **Was holt ihn zurück?** Ein Match, das gerade eng ist, und ein offenes Duell (9, 12).

## Zwei Regeln für alle zwölf

**Eine Stelle für Meldungen.** Auf „Start“ steht rechts unter der großen Zahl schon heute entweder der Zustand oder ein Problem. Dort kommt höchstens ein Satz mit höchstens einem Knopf hin, in dieser Reihenfolge: Problem, falsches Deck (5), Auffälligkeit (7), seit du weg warst (3). Keine neue Seite, kein neuer Menüpunkt.

**Notizen je Match.** Der Verlauf liegt im Ordner der Aufnahme und wird mit ihr gelöscht. `after_match` in `bot.rs` rechnet deshalb gleich nach dem Match die wenigen Werte aus, die 3, 7, 11 und 12 brauchen, und hängt sie an `daten/instances/<Konto>/notizen.jsonl` an (neu). Ohne Aufnahme schreibt der Bot nach `vision/data/phone/debug/trace.jsonl`. Dort landen alle Konten in derselben Datei. Dann nur beim einzigen Konto rechnen.

## 1. Siege bleiben

**Nutzen:** Du wachst auf, der Bot hat um 23 Uhr ein großartiges Match gewonnen, und die Aufnahme ist noch da.

**Daten:** `record.keep` (30) und `record.keep_gb` (5) in `store.rs`; gelöscht wird in `matches::prune` und zusätzlich in `prune_disk` im Bot. Ergebnis aus `matches.jsonl`.

**Berechnung:** Nach einem Sieg wandert der Ordner aus `recordings/<Konto>/` nach `behalten/<Konto>/`. Behalten werden die letzten 50 Siege. Keine Mindestmenge nötig.

**Ergebnis:** 19,9 Matches je Stunde, 30 Aufnahmen reichen also 1,5 Stunden zurück. Vom 11.12. 17:41 bis 12.12. 13:43 spielte der Bot 173 Matches mit 8 Siegen, unter den letzten 30 sind noch 2. Ein Match braucht rund 29 MB (208 Bilder zu 139 KB), 50 Siege also 1,5 GB.

**Ort und Text:** Einstellungen, Bot, Aufnahmen. „Siege länger behalten“, darunter „Die letzten 50 Siege bleiben, auch wenn ältere Aufnahmen gelöscht werden“.

**Fallstricke:** Der Ordner muss außerhalb von `CLASHBOT_RECORD_DIR` liegen, sonst löscht der Bot ihn trotzdem. `detail`, `frames`, `frame` und `has_frames` müssen an beiden Orten suchen.

## 2. Echtes Ergebnis und dein Gegner

**Nutzen:** Neben dem Match steht, was wirklich herauskam, gegen wen und wie viele Trophäen es brachte. Heute sieht jeder Spieler sofort, dass „Sieg 1:0“ nach 1:30 nicht stimmen kann.

**Daten, Stufe 1:** `ticks`, `crowns_own`, `crowns_enemy`, `tower_hp`, `t` in `matches.jsonl`. **Stufe 2:** offizielle API, `/players/<Tag>/battlelog`, mit dem Schlüssel, den Orange schon hat. Felder laut alter App (`quelle/clashbot_app/trophies.py`, `fetch_battles`): `battleTime`, `team[0].crowns`, `team[0].trophyChange`, `opponent[0].name`, `opponent[0].crowns`, `opponent[0].cards[].name`. Ziel ist `battles.jsonl`; `store.rs` übernimmt diese Datei schon aus der alten App, aber niemand liest sie.

**Berechnung, Stufe 1:**
- Beginnt eine Zeile weniger als 7 s nach dem Ende der vorigen (`t` minus `ticks`/20), ist es dasselbe Match. Dann zusammenlegen und die höheren Kronen nehmen.
- Endet ein Match vor 2:55 (3500 Ticks), ist ein König gefallen, der Gewinner hat 3 Kronen. Bei Gleichstand gilt es als verloren, wenn der eigene König unter 95 % steht.
- Gleichstand ab 4:55: Der Turm mit den wenigsten Leben verliert, wie beim Stechen im Spiel.
- Alles andere heißt „Ergebnis unklar“ und zählt nicht als Unentschieden.

**Berechnung, Stufe 2:** 25 s nach dem Match, zusammen mit `trophy_check`, den neuesten Kampf holen, der noch keinem Match gehört. Er ersetzt das Ergebnis aus Stufe 1.

**Ergebnis:** 281 von 306 Matches endeten vor 2:55, keines hat 3 Kronen, 28 davon stehen als Unentschieden da. 21 Matches waren in Stücke zerlegt, am Abend des 12.12. keines mehr. Nach den Regeln bleiben 304 Matches: 15 Siege (10 davon mit 3 Kronen), 271 Niederlagen (252 mit 3 Kronen), 18 unklar. Der heutige Bot berichtigt frühe Niederlagen schon selbst (`result_source`), Siege aber nicht: Das Leben des gegnerischen Königsturms wurde in 145 531 Bildern kein einziges Mal gelesen. Stufe 2 lässt sich ohne Schlüssel nicht prüfen.

**Ort und Text:** Matches, in der grauen Zeile neben dem Ergebnis: „12. Dezember, 19:45, gegen {Name}, {n} Trophäen“. Darunter eine Zeile „Sein Deck:“ mit acht Kartennamen. Sonst „Ergebnis unklar“.

**Fallstricke:** Die API merkt sich nur 25 Kämpfe, das sind 1,3 Stunden, also nach jedem Match abrufen. Kämpfe, die der Nutzer selbst spielt, stehen auch darin. Ob `battleTime` Anfang oder Ende meint, beim ersten echten Abruf prüfen. Diese Funktion gehört vor 10 und 12, sonst werden falsche Ergebnisse geteilt und verglichen.

## 3. Seit du weg warst

**Nutzen:** Morgens steht in einem Satz, wie die Nacht lief, und ein Knopf öffnet das eine Match, das sich lohnt.

**Daten:** Zeitpunkt, zu dem das Fenster zuletzt sichtbar war (neu in den Einstellungen), `date`, `t`, `crowns_*` aus `matches.jsonl`, `towers` aus dem Verlauf.

**Berechnung:** Alle Matches seit diesem Zeitpunkt, auch über Mitternacht. Das Match zum Ansehen ist der Sieg mit dem größten Rückstand: Leben der beiden Gegnertürme minus Leben der eigenen. Dabei zählen die ersten 20 s nicht, es gilt die Mitte aus 5 Werten, und ein Turm kann nie Leben gewinnen. „Nach Rückstand“ heißt es ab 1000 Leben, „in letzter Sekunde“, wenn der entscheidende Turm ab 2:40 fällt und das Match bis zum Ende der drei Minuten ging, „knapp“ bei höchstens 400 Leben am schwächsten eigenen Turm. Der Satz erscheint ab 5 Matches und einer Stunde Abwesenheit. Ohne Sieg gibt es keinen Knopf.

**Ergebnis:** Weg vom 11.12. 17:41 bis 12.12. 13:43: 173 Matches, 8 Siege, 151 Niederlagen, 6,1 Stunden gespielt. Ausgewählt wird 12:18 Uhr, ein 2:0 nach 1806 Leben Rückstand. Am Abend darauf wäre es 19:45 Uhr: 2333 Leben zurück bei 2:01, der entscheidende Turm fällt bei 2:48. Von 15 Siegen bekommen 5 eine Begründung, bei den übrigen 10 steht nur die Uhrzeit.

**Ort und Text:** Start, an der Stelle für Meldungen. „Seit gestern, 17:41 Uhr: 8 Siege, 151 Niederlagen. Um 12:18 Uhr nach Rückstand gewonnen.“ Knopf „Ansehen“. Nach dem Lesen verschwindet der Satz.

**Fallstricke:** `matches::stats` nimmt nur Zeilen mit dem heutigen Datum, um 0 Uhr springt die Startseite also auf null. Genau dann ist die Nacht zerschnitten. Braucht Nr. 1, sonst ist das beste Match schon gelöscht.

## 4. Karten auf der Kurve

**Nutzen:** Du fährst über einen Knick im Elixier und liest „1:24, Hog Rider“. Aus der Linie wird eine Geschichte.

**Daten:** `actions[].slot`, `actions[].tile`, `hand_names`, `tick` im Verlauf. `detail()` liest diese Datei ohnehin.

**Berechnung:** Karte ist `hand_names[slot]`. Gezeigt wird sie nur, wenn sie in mindestens einem Drittel der Bilder der nächsten 3 s nicht mehr auf der Hand ist. Keine Mindestmenge.

**Ergebnis:** 4057 Karten, kein Name fehlt. Bestätigt sind 83 % (10.12.), 94 % (11.12.) und 99 % (12.12.). Im Median 11 Karten je Match, höchstens 70.

**Ort und Text:** Matches, als kleine Punkte auf der vorhandenen Kurve, Text nur beim Zeigen: „1:24, Hog Rider“. In der Aufnahme steht die letzte Karte unter dem Elixier.

**Fallstricke:** 41 % der Karten folgen in weniger als 3 s auf die vorige, feste Beschriftungen würden sich überdecken. `MusketeerEvo` und `CannonEvo` sind dieselben Karten in entwickelter Form. Die acht Namen müssen in allen Sprachen so heißen wie im Spiel. Handkarten im laufenden Match hat der Besitzer abgelehnt; das hier ist nur der Rückblick.

## 5. Falsches Deck

**Nutzen:** Du hast abends selbst gespielt und dein Deck gewechselt. Orange merkt es im ersten Match und stellt es auf Knopfdruck um, statt die ganze Nacht zu verlieren.

**Daten:** Ausgabe des Bots „deck check failed: n/8“ (`vision_runner.py`, nach 40 Kampfbildern; `bot.rs` beachtet sie nicht) und `deck_cards_seen` in `matches.jsonl`. Mit Schlüssel schon vor dem Start: `currentDeck` aus `/players/<Tag>`.

**Berechnung:** Weniger als 3 erkannte Karten nach 40 Bildern, wie im Bot. Mit API: Die acht Namen weichen ab.

**Ergebnis:** 28 Matches ab 60 s haben das Feld, alle mit 7 bis 10 erkannten Karten, also kein Fehlalarm. Ein Match mit falschem Deck fehlt in den Daten, ob die Warnung dann kommt, ist ungeprüft.

**Ort und Text:** Start, an der Stelle für Meldungen, und als letzter Schritt der Einrichtung. „Im Spiel ist ein anderes Deck gewählt. Der Bot spielt nur Hog 2.6.“ Knopf „Deck übernehmen“.

**Fallstricke:** Weder die Einrichtung noch die Oberfläche erwähnt das Deck bisher. Den fertigen Weg gibt es in der alten App (`emulator.py`, `copy_deck`: Link zum Kopieren, das Spiel fragt nach). Der Bot zählt entwickelte Karten doppelt, deshalb nie „10 von 8“ anzeigen. Wem Karten fehlen, dem hilft der Knopf nicht; die alte App kannte dafür `missing`.

## 6. Der ganze Tag in „Matches“

**Nutzen:** Du klickst auf der Startseite auf den Sprung um 3 Uhr und landest in genau diesem Match.

**Daten:** `matches.jsonl` vollständig; `stats()` gibt nur die letzten 40 weiter (`recent`).

**Berechnung:** Zeilen des gewählten Tages, je 40 auf einmal. Keine Mindestmenge.

**Ergebnis:** Die letzten 40 reichen bis 13:02 Uhr zurück, etwa zwei Stunden Spielzeit. Erreichbar sind 13 % der Matches und 4 von 15 Siegen. Am 11.12. waren es 173 an einem Tag.

**Ort und Text:** Matches, mit denselben Tagespfeilen wie auf Start. Die Zahlen darüber werden anklickbar: Ein Klick auf „8 Siege“ zeigt nur die Siege, der nächste wieder alle. Hinweis beim Zeigen: „Nur Siege zeigen“. Kein neuer Knopf.

**Fallstricke:** Sobald Trophäen gemessen werden, ist die Linie auf Start gar nicht anklickbar (`open` in `Start.tsx` verlangt `!measured`). Für Zeilen ohne `date` rät die App den Tag, sie bleiben wie bisher außen vor.

## 7. Orange merkt, wenn etwas nicht stimmt

**Nutzen:** Der Bot steht seit einer Stunde stumm herum oder der PC ist zu langsam. Du erfährst es nach drei Matches und nicht am Morgen.

**Daten:** `actions` und `t` im Verlauf; `frames`, `ticks`, `tap_ok`, `tap_fail` in `matches.jsonl`.

**Berechnung,** jeweils über die letzten 5 Matches:
- Stumm: In mindestens 3 liegen zwischen letzter Karte und Ende 30 s oder mehr.
- Langsam: Der Median von `frames` / (`ticks` / 20) liegt unter 2 Bildern je Sekunde.
- Tipps: Mindestens 20 Tipps, davon 20 % nicht angekommen.

**Ergebnis:** „Stumm“ schlägt an 19 von 301 Stellen an, zuerst am 12.12. um 19:39 Uhr, davor nie. „Langsam“ trifft 92 Stellen in 3 zusammenhängenden Phasen; je Tag waren es 0,6, dann 3,1, dann 5,8 Bilder. Tipps kamen fast immer an: 9 von 3584 nicht.

**Ort und Text:** Start, an der Stelle für Meldungen, und einmal aufs Handy. „In 3 der letzten 5 Matches hat der Bot am Ende mindestens 30 Sekunden nichts gespielt.“ Knopf „Züge vorausrechnen“, nur solange das aus ist. „Der Bot sieht nur 1,5 Bilder je Sekunde, sonst 5,8.“ Knopf „Einstellungen“.

**Fallstricke:** Höchstens eine Meldung am Tag je Art. Ob Vorausrechnen gegen das Verstummen hilft, ist nicht belegt (`BEFUND-bot-hoert-auf.md`), also nicht versprechen. Das Tempo erklärt die Niederlagen nicht: unter 2 Bildern 4 Siege in 98 Matches, darüber 11 in 207. Auf einem Rechner ohne NVIDIA-Karte wäre „langsam“ Dauerzustand; dort mit dem eigenen Üblichen vergleichen.

## 8. Warum der Bot stillstand

**Nutzen:** Auf der Linie des Tages steht statt „Pause“ der Grund: Zeitplan, Neustart oder du selbst.

**Daten:** Fehlen heute. Rust kennt jeden Grund (`alert`, `pause`, `stop`, `halt` und `recover` in `bot.rs`), schreibt ihn aber nur als deutschen Text ins Protokoll. Neu: `daten/instances/<Konto>/ereignisse.jsonl` mit `ts` und der vorhandenen Meldung (`k`, `a`), dazu jede Minute ein Lebenszeichen.

**Berechnung:** Für jede Lücke über 18 Minuten (Grenze in `Start.tsx`) das erste Ereignis nach dem letzten Match. Fehlen die Lebenszeichen, war der PC aus.

**Ergebnis:** 4 Lücken: 21, 20, 94 und 357 Minuten, zusammen über 8 Stunden. Für keine steht ein Grund in den Daten.

**Ort und Text:** Start, an derselben Stelle wie heute „Pause“: „Zeitplan“, „Von dir gestoppt“, „Grenze erreicht“, „Neustart“, „PC war aus“. Der ganze Satz erscheint beim Zeigen.

**Fallstricke:** Über der Lücke sind nur 104 Pixel Platz, längere Wörter auf Russisch und Französisch prüfen. Gilt nur ab dem Einbau, alte Lücken heißen weiter „Pause“.

## 9. Jetzt zuschauen

**Nutzen:** Du sitzt auf dem Sofa, das Handy meldet Verlängerung bei 1:1, mit Bild. Du siehst die letzten zwei Minuten live.

**Daten:** `LIVE`-Zeile des Bots: `k` (Tick), `tw` (Leben der Türme als Anteil), `cr` (Kronen). `bot.rs` liest alle drei schon.

**Berechnung:** `k` ab 3640 (Verlängerung), oder `k` ab 2400 bei gleichen Kronen und auf beiden Seiten ein stehender Turm mit höchstens 26 % (800 Leben). Einmal je Match, höchstens alle 30 Minuten.

**Ergebnis:** 13 von 305 Matches (4,3 %): 5 Verlängerungen, 8 vor Schluss eng. Bei diesem Tempo etwa alle 71 Minuten eins.

**Ort und Text:** Einstellungen, Handy, Nachrichten: „Spannende Matches melden“, darunter „Höchstens alle 30 Minuten, mit Bild“. Nachricht: „Verlängerung, 1:1. Jetzt zuschauen lohnt sich.“

**Fallstricke:** Falsch gelesene Türme lösen aus, deshalb muss die Bedingung 2 Sekunden lang gelten. Das Bild kostet Sekunden und darf den Bot nicht aufhalten; `alert` macht es schon in einem eigenen Thread. Nachts greift die Stummschaltung des Handys, Orange braucht keine eigene.

## 10. Match als kurzes Video

**Nutzen:** Du ziehst das Comeback von heute Nacht in den Gruppenchat, 21 Sekunden lang.

**Daten:** Bilder `HHMMSS_tNNNNNN.jpg` im Ordner der Aufnahme. ffmpeg liegt in `Programm/bot/tools`.

**Berechnung:** Alle Bilder des Matches in Reihenfolge, 10 je Sekunde, H.264. Ab 60 Bildern.

**Ergebnis:** Am 12.12. im Median 208 Bilder je Match, also 21 s (die mittlere Hälfte: 14 bis 25 s). Eine Probe mit 45 echten Bildern ergab 48 KB je Bild in einem älteren Format, zusammen etwa 10 MB.

**Ort und Text:** In „Aufnahme ansehen“ neben „Schließen“: „Als Video speichern“. Danach öffnet sich der Ordner mit der markierten Datei.

**Fallstricke:** Der Bot schreibt Messwerte und Kästen in jedes Bild (`DBG.draw`, letzte Zeilen der Schleife in `vision_runner.py`). Ohne diese Änderung ist das Video nicht vorzeigbar. Oben links stehen Name und Clan des Gegners: die oberen 110 von 1170 Pixeln abschneiden. ffmpeg ist die Fassung ohne x264; `h264_mf` ist enthalten, gestartet habe ich es nicht. Während der Bot spielt, mit niedrigem Vorrang rechnen.

## 11. Handschrift des Bots

**Nutzen:** Ein Spielfeld mit Punkten zeigt, wohin dein Bot am liebsten spielt. Zwei Modelle sehen darauf sichtbar verschieden aus.

**Daten:** `actions[].tile` (Spalte 0 bis 17, Reihe ab der eigenen Grundlinie) und Karte wie in Nr. 4, `model` aus `matches.jsonl`.

**Berechnung:** Punkte je Feld, Größe nach Häufigkeit, je Karte und Modell. Ab 100 bestätigten Karten insgesamt und 30 je Karte. Ein Satz nur, wenn mindestens 30 % auf ein Feld oder 80 % auf eine Seite fallen.

**Ergebnis:** Hog Rider: 581-mal gespielt, 78 % auf demselben Feld vor der rechten Brücke, 85 % über rechts. Von 28 zuerst gefallenen Gegnertürmen waren 24 rechts. Eisgeist: 43 % hinter dem eigenen König. Der Feuerball verteilt sich auf 95 Felder, dort gibt es richtigerweise keinen Satz.

**Ort und Text:** Einstellungen, Bot, unter „Modell“: „So spielt er“, Knopf „Ansehen“. Vollbild wie die Aufnahme, acht Kartennamen zum Umschalten. „Hog Rider: 85 % über rechts.“ Knopf „Bild kopieren“ zum Verschicken.

**Fallstricke:** `tile` ist das gewünschte Feld; ungültige Felder verschiebt das Spiel. Keine Deutung wie „besser über links“, das geben die Daten nicht her. Spielfeld selbst zeichnen, keine Grafik aus dem Spiel.

## 12. Duell zweier Spielweisen

**Nutzen:** „Ist das neue Modell wirklich besser?“ Du lässt beide über Nacht abwechselnd antreten und schaust morgens nach dem Stand.

**Daten:** `model` in `matches.jsonl`. Den Text setzt Orange selbst über `CLASHBOT_MODEL_NAME`, dort passt auch der Name eines Presets hinein, ohne den Bot zu ändern. Ergebnisse aus Nr. 2.

**Berechnung:** Wechsel nach je 5 Matches, damit Uhrzeit und Gegner beide gleich treffen. Wahrscheinlichkeit, dass B öfter gewinnt, aus zwei Beta-Verteilungen (1 + Siege, 1 + Nichtsiege). Entschieden ab 99,5 %, frühestens nach 30 Matches je Seite, Schluss bei 200. Unklare Ergebnisse zählen nicht.

**Ergebnis:** 12.12. gegen 10.12. (7 von 91 gegen 0 von 42 Siegen): 95,6 %, noch offen. 12.12. gegen 11.12. (8 von 173): 85,3 %, offen. Nachgestellt mit 1500 Duellen: Bei 35 gegen 50 % Siegen fällt in 79 % der Fälle eine Entscheidung, dann im Median nach 90 Matches je Seite, das sind 9 Stunden. Bei 40 gegen 50 % nur in 43 %. Sind beide gleich stark, wird in 6 % der Fälle trotzdem ein Sieger genannt.

**Ort und Text:** Einstellungen, Bot, unter „Modell“: „Gegen ein anderes antreten lassen“. Während es läuft: „{A}: {s} Siege aus {n}. {B}: {s} Siege aus {n}. Noch offen.“ Am Ende als Nachricht: „{B} gewinnt öfter: {s} von {n} gegen {s} von {n}.“

**Fallstricke:** Jeder Wechsel startet den Bot in der Lobby neu. Die Siegquote unter „Modell“ sucht nach dem Dateinamen, ein Zusatz im Namen muss dort abgetrennt werden. Trophäen und damit Gegner verschieben sich während des Duells. Zwei fast gleiche Spielweisen bleiben offen, und genau das muss dort stehen.

## Verworfen

1. **Angstgegner je Karte.** Der Bot will in 257 von 264 Matches einen Ritter gesehen haben, die Erkennung setzt ihn offenbar auch bei Unsicherheit ein. Eine Liste daraus wäre erfunden. Erst mit den echten Decks aus Nr. 2 und genug Siegen neu prüfen.
2. **Beste Uhrzeit zum Spielen.** Oben stünde 17 Uhr mit 1 Sieg aus 5 Matches. 19 Uhr hat 5 von 26, die drei Stunden danach zusammen 1 von 114. An diesen drei Tagen änderte sich auch das Tempo des Bots von 0,6 auf 5,8 Bilder je Sekunde, Uhrzeit und Umbau lassen sich nicht trennen. Trotzdem würde jemand seinen Zeitplan danach stellen.
3. **Deine stärkste Karte.** Jede der acht Karten kommt in Siegen 1,5- bis 2,4-mal so oft vor wie in Niederlagen, einfach weil der Bot dort mehr spielt. Die Rangliste sagt nichts über die Karte.
4. **Siegchance in Prozent im laufenden Match.** Nach dem ersten Turm ist es entschieden: In allen 273 Matches mit Sieger gewann, wer den ersten Turm holte. Davor reichen 15 Siege nicht, um eine Prozentzahl zu prüfen, sie wäre geraten.
5. **Abzeichen, Stufen und Siegesserien.** Längste Siegesserie: 1. Längste Niederlagenserie: 21. Abzeichen ohne Zweck hasst der Besitzer, und sie belohnen Laufzeit statt guter Matches.

Nicht noch einmal vorgeschlagen, weil schon abgelehnt oder falsch: Elixier des Gegners und Handkarten im laufenden Match.

## Was ich nicht prüfen konnte

Kampfliste der API (kein Schlüssel, keine Daten), der Link zum Kopieren des Decks, ffmpeg mit `h264_mf`, und ob die Schwellen aus 5, 7 und 9 beim heutigen Stand des Bots noch passen. Nach der ersten Nacht mit echten Matches `nutzer.py` auf deren Dateien laufen lassen.
