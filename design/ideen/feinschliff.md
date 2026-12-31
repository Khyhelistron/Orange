# Feinschliff für Orange

Stand: 25. Dezember 2026, 12:19 Uhr. Grundlage sind der Quelltext, die Bilder in `bewertung/bericht` (die neuesten vom 23. Dezember) und die Testdaten in `testdaten/matches.jsonl`.

**Zur Verlässlichkeit.** Ich habe gelesen und gerechnet, nichts gestartet. Wo „gerechnet“ steht, kommt die Zahl aus den Maßen im Code und nicht von einem Bild. Lastwerte sind Schätzungen und müssen mit `test\leistung.ps1` nachgemessen werden. Während ich schrieb, wurde am Quelltext gearbeitet: Skins, Kopfzeile und Skinwechsel sind neu dazugekommen (`Skins.tsx`, `Head.tsx`, `Party.tsx`, `wear.ts`). Alle Zeilen sind gegen den Stand oben geprüft und können sich weiter verschieben.

**Was die Testdaten für die Bewegung bedeuten.** Von 306 gespeicherten Matches mit mindestens einer Minute Spielzeit waren 15 Siege, 258 Niederlagen und 33 Unentschieden. Kein Sieg hatte drei Kronen, keine Serie war länger als ein Sieg. Ein Match dauerte im Schnitt 127 Sekunden. Der neue Bot spielt besser, das Verhältnis wird sich also ändern. Trotzdem gilt: Die Niederlage ist bisher der häufigste Moment. Sie muss am ruhigsten und kürzesten sein. Der Sieg darf auffallen, weil er selten ist.

---

# A) Animationsplan

## Die Regeln

1. **Ein Hauptdarsteller.** Es bewegt sich immer nur eine Sache groß. Meistens ist es die Scheibe im Schriftzug. Sie bleibt dort: keine zweite Scheibe auf der Seite.
2. **Die Scheibe hat eine Sprache.** Ein Stück weiter (60°) heißt „es geht voran“. Öffnen und drehen heißt „ich arbeite“. Hüpfen heißt „gewonnen“. Weil sie sechs gleiche Stücke hat, sieht sie nach jedem 60°-Schritt genauso aus wie vorher. Sie steht also nie schief, und zwischen den Schritten läuft nichts.
3. **Bild und Ton kommen aus einer Hand.** Eine Funktion löst beides aus. Der Anfang ist da: `party()` in `Party.tsx:5` kennt win, crowns3 und goal, bisher hört aber niemand zu. Sie sollte alle Namen aus `EVENTS` kennen (`skin.ts:12`), auch open, start, loss, draw, tower und lost. Kommt ein neuer großer Moment, während einer läuft, springt der alte an sein Ende.
4. **Nichts blockiert.** Jeder Knopf ist während jeder Bewegung bedienbar.
5. **Unsichtbar heißt aus.** Ist das Fenster verborgen oder minimiert (`document.hidden`), entfällt die Bewegung. Beim Zurückkommen steht sofort der Endzustand da, nichts wird nachgeholt.
6. **Lesefehler feiern nicht.** Turm und Krone lösen erst aus, wenn zwei `LIVE`-Zeilen hintereinander dasselbe sagen.

## Werte für alles

| Name | Wert | Wofür |
| --- | --- | --- |
| `raus` | `cubic-bezier(.22, 1, .36, 1)` | alles, was ankommt (steht schon in `bar-chart.tsx`) |
| `rein` | `cubic-bezier(.4, 0, 1, 1)` | alles, was geht |
| `schritt` | `cubic-bezier(.34, 1.25, .64, 1)` | die Scheibe, ein Stück weiter |
| Feder `fest` | Steifigkeit 480, Dämpfung 38 | Unterstrich, Reiter. Ruhe nach etwa 210 ms, kein sichtbares Überschwingen |
| Feder `weich` | 340 / 22 | Zahlen, „Sieg“. Ruhe nach etwa 360 ms, 10 % Überschwingen |
| Feder `munter` | 420 / 20 | Punkte und Kronen. Ruhe nach etwa 400 ms, 17 % Überschwingen |

Alle Zeiten unten gelten für `move.pace` 1. Andere Skins teilen durch ihr Tempo, höchstens aber bis 2,6 Sekunden für einen ganzen Moment.

## Rechenbudget

Der Kommentar an `Busy` (`ui.tsx:50`) nennt das Maß: Eine Dauerbewegung kostete ein Drittel eines Kerns. Ich rechne deshalb mit *Anteil der bewegten Zeit × 33 %*, bei der geöffneten Scheibe mit 50 %, weil dort jedes Bild ein neuer Pfad entsteht.

| Zustand | Bewegte Zeit | Last (geschätzt) |
| --- | --- | --- |
| Bot aus, App offen | 0 | 0 % |
| Suche und Lobby, heute (`Busy`: 900 ms alle 3,5 s) | 26 % | 8 bis 9 % |
| Suche und Lobby, neu (480 ms alle 5 s) | 10 % | etwa 3 % |
| Während des Matches | rund 1,5 s in 127 s | unter 1 % |
| Ein ganzes Match mit Ende | rund 3 bis 4 s in 150 s | etwa 1 % |

Zwei Änderungen sparen mehr als jede weggelassene Animation:

- **Nur neu zeichnen, was sich ändert.** Jede `LIVE`-Zeile zeichnet heute jede Seite neu, auch Matches und Einstellungen, denn `useStore` liefert immer den ganzen Speicher (`store.ts:56`, `store.ts:84`). `live` braucht eine eigene Abfrage, die nur Match und kleine Ansicht nutzen.
- **Verborgen heißt still.** Rust schickt `live` auch, wenn das Fenster nur neben der Uhr liegt (`app.rs:116`). Dort zuerst fragen, ob das Fenster sichtbar ist.

## Die Momente im Überblick

| Moment | Dauer | Wer bewegt sich | Rang |
| --- | --- | --- | --- |
| Programmstart | 900 ms | Scheibe rollt herein, Linie wächst | 2 |
| Start des Bots | bis 3,1 s | Scheibe öffnet sich und dreht | 1 |
| Suche | 480 ms alle 5 s | Scheibe, ein Stück weiter | 1 |
| Matchbeginn | 620 ms | beide Seiten kommen herein | 2 |
| Turm fällt | 480 ms | Balken läuft leer und wird flach | 1 |
| Eigene Krone | 780 ms | Krone fliegt vom Turm zur Zahl | 2 |
| Sieg | 1,5 s, dann Start | Scheibe hüpft, „Sieg“ ersetzt die Uhr | 1 |
| Drei-Kronen-Sieg | 2,3 s, dann Start | drei Kronen, Scheibe ganz offen | 3 |
| Niederlage | 900 ms, dann Start | nur Text, Zahl und Linie | 1 |
| Pause | 220 ms | Zahl und Linie werden blass | 2 |
| Ziel erreicht | 900 ms | Scheibe rollt einmal herum, Haken | 2 |
| Serie | bis 700 ms | die letzten Stücke der Linie | 3 |
| Seitenwechsel | 270 ms | Seite, Unterstrich, Scheibe ein Stück | 1 |
| Zahlenwechsel | 180 bis 700 ms | nur Ziffern, die sich ändern | 1 |
| Skinwechsel | 620 ms, dann 320 ms | Kreis vom Klick aus, dann die Scheibe ein Stück | 2 |
| Leere Zustände | 700 ms, einmal | Grundlinie | 3 |
| Kleine Ansicht | 230 ms | Inhalt blendet um | 1 |

Rang 1 zuerst bauen: Diese Momente sieht man täglich.

## 1. Programmstart

- **0 bis 700 ms:** Die Scheibe rollt vom linken Fensterrand an ihren Platz, ohne zu rutschen. Ein Stück (60°) entspricht 22,3 px Weg (Radius 21,3 px). Bei 1200 px Fensterbreite sind es sechs Stücke, also `translateX(-134px → 0)` und `rotate(-360° → 0)`, beide mit `raus`. Bei anderen Breiten so viele ganze Stücke, bis sie draußen beginnt.
- **380 bis 620 ms:** „range“ erscheint, `opacity 0 → 1`, `translateX(-8px → 0)`.
- **200 bis 900 ms:** Die große Zahl rollt einmal durch, die Linie wächst in 700 statt 1300 ms, der Endpunkt landet zuletzt.
- **Dezember:** Die Kugel kommt am Faden herunter, `translateY(-110px → 0)`, Feder 180/17, und pendelt danach aus.
- **Sagt:** Orange ist da, und das ist dein Stand.
- **Ohne Bewegung:** Alles steht im ersten Bild.
- **Last:** einmal unter einer Sekunde. Erst beginnen, wenn das Fenster sichtbar ist (nach `w.show()`, `main.tsx:126`), sonst läuft der Anfang ungesehen.
- **Nicht** beim Start mit Windows und nicht beim Öffnen neben der Uhr. Dort steht alles sofort.

## 2. Start des Bots

- **0 ms:** Der Knopf bleibt an seiner Stelle, nur sein Text wechselt zu „Startet“ (90 ms, gibt es schon).
- **0 bis 1,6 s:** Die Scheibe öffnet sich und dreht: `Slice.run(300)`. Danach `halt(1.1)`, sie rollt in 1,1 bis 1,5 s zu.
- **Danach:** Solange Android noch hochfährt, geht es im Takt der Suche weiter (Moment 3). Nicht durchdrehen lassen: Der Start von MuMu kann Minuten dauern und braucht den Prozessor selbst.
- **Scheitert der Start:** `halt(.6)`, dann erscheint der Fehlertext. Kein Wackeln, kein Rot im Logo.
- **Sagt:** Dein Klick ist angekommen, Orange arbeitet.
- **Ohne Bewegung:** Knopftext „Startet“ und ein stehender oranger Punkt.
- **Last:** etwa ein halber Kern für 3 Sekunden, einmal pro Lauf. `Logo` kann das schon über `busy`, benutzt es aber nur in der Einrichtung (`Head.tsx:15`).

## 3. Suche nach einem Gegner

- **Alle 5 s:** Die geschlossene Scheibe rückt ein Stück weiter, `rotate 0 → 60°`, 480 ms, `schritt`. Danach unsichtbar auf 0 zurücksetzen.
- Der Punkt neben „Sucht einen Gegner“ steht still. Zwei Taktgeber wären einer zu viel. In der kleinen Ansicht gibt es kein Logo; dort pulst stattdessen der Punkt im selben Takt.
- **Sagt:** Es läuft, du musst nichts tun.
- **Ohne Bewegung:** Text und stehender Punkt.
- **Last:** etwa 3 %. Die Scheibe bekommt `will-change: transform`, solange der Bot sucht, und der Pfad bleibt unverändert.

## 4. Matchbeginn

Ausgelöst vom ersten `LIVE`-Bild, nicht schon vom Wechsel zu „Im Match“. Vorher steht dort „Wartet auf das erste Bild“.

- **0 bis 380 ms:** „Du“ mit Kronen kommt von links (`translateX(-32px → 0)`), „Gegner“ von rechts (`32px → 0`), beide mit `opacity`, `raus`.
- **80 bis 440 ms:** Die Uhr, `scale .94 → 1`, Feder `weich`.
- **140 bis 620 ms:** Die Turmbalken füllen sich von außen nach innen, je Zeile 60 ms später, 360 ms, `raus`. Bewegt wird die Füllung mit `translateX(-100% → 0)` in der runden Schiene, nicht ihre Breite (`Match.tsx:39`).
- Die Knöpfe unten stehen fest.
- **Sagt:** Zwei Seiten, jetzt gilt es.
- **Ohne Bewegung:** Der Spielstand erscheint fertig.
- **Last:** einmal 620 ms je Match.

## 5. Ein Turm fällt

- **0 bis 300 ms:** Der Rest des Balkens läuft nach außen weg, `cubic-bezier(.5, 0, .9, .5)`: langsam los, schnell zu Ende, wie etwas, das kippt.
- **300 bis 480 ms:** Die leere Schiene wird flach, `scaleY(1 → .16)`, `raus`. Heute bleibt sie dick und sieht aus wie ein Balken mit 0 %. Die kleine Ansicht macht es schon richtig (`Mini.tsx:13`).
- **320 bis 480 ms:** „zerstört“ erscheint, `translateY(6px → 0)` und `opacity`.
- Beide Seiten bewegen sich gleich. Den Unterschied machen die Farbe und die Krone.
- **Fällt der Königsturm,** ist das Match vorbei: gleich weiter zu Moment 7, 8 oder 9.
- **Sagt:** Dieser Turm ist weg.
- **Ohne Bewegung:** Die Schiene ist sofort flach, „zerstört“ steht da.

## 6. Krone

- **Du gewinnst eine:** Aus dem flach gewordenen Turm des Gegners fliegt eine Krone zu deiner Zahl. 560 ms, `scale .5 → 1`. Waagerecht `cubic-bezier(.3, 0, .2, 1)`, senkrecht `cubic-bezier(.2, .7, .3, 1)`; aus den zwei Kurven wird ein Bogen. Beim Landen wechselt die Zahl (Feder `weich`, gibt es schon), und die Krone neben ihr macht `scale 1 → 1.15 → 1` in 220 ms.
- **Der Gegner gewinnt eine:** Nur die Zahl wechselt, und seine Krone wird kräftig. Kein Flug.
- **Drei auf einmal** (Königsturm): ein einziger Flug.
- **Sagt:** Dieser Turm hat dir diese Krone gebracht.
- **Ohne Bewegung:** Zahl und Krone wechseln sofort.
- **Last:** ein Element, unter 800 ms, in den Testdaten bei etwa jedem neunten Match.

## 7. Sieg

**Voraussetzung:** Heute verschwindet die Match-Seite, bevor das Ergebnis da ist. Die Phase wechselt sofort zu „In der Lobby“, das Ergebnis kommt mindestens 600 ms später (`bot.rs:525`). Die Seite soll deshalb stehen bleiben, bis das Ereignis `match` eintrifft, höchstens 2,5 s. Bei „Sofort stoppen“ und bei Neustarts wechselt sie gleich.

- **0 bis 120 ms:** Die Uhr geht, `translateY(0 → -12px)`, `opacity`, `rein`.
- **60 bis 420 ms:** An ihrer Stelle erscheint „Sieg“ in derselben Größe, `scale .9 → 1`, Feder `weich`.
- **0 bis 1,5 s:** Die Scheibe dreht schnell an (`run(620, 9)` für 330 ms, dann `halt(.95)`), hüpft 20 px hoch (620 ms, Wurfparabel) und danach 3 px (260 ms). Am höchsten Punkt fliegen die sechs Stücke auseinander, `burst` 15, und kommen zurück. Das ist die Szene „Sieg“ aus `design/logos/logo-animation.mp4`, verkleinert auf den Schriftzug.
- **Ab 1,5 s:** Wechsel zu Start. Die Zahl rollt um eins weiter, das neue orange Stück der Linie wächst in 420 ms, der Punkt landet mit Feder `munter`.
- **Dezember:** Die Kugel hängt am Faden, also kein Hüpfer, nur Drehung und Auseinanderfliegen.
- **Andere Skins:** `burst` ohne Hüpfer, die Stücke fliegen weiter (26), 900 ms. `juice` hüpft 12 px, beim Landen spritzen drei Tropfen 18 bis 30 px weit und verblassen in 420 ms. `none` zeigt nur „Sieg“.
- **Auf einer anderen Seite:** Die Scheibe rollt einmal herum (360°, 700 ms, `raus`). Die Seite wechselt nicht.
- **Im Baukasten** ruft „Zeigen“ schon `party("win")` auf (`Skins.tsx:249`). Es passiert noch nichts, bis diese Bewegung gebaut ist.
- **Sagt:** Gewonnen, und hier steht es in deiner Linie.
- **Ohne Bewegung:** „Sieg 1:0“ steht 1,5 s an der Stelle der Uhr, dann Start.
- **Last:** etwa ein halber Kern für 1,5 s.

## 8. Drei-Kronen-Sieg

- **60 bis 700 ms:** „Sieg“ wie oben. Daneben erscheinen statt der Zahl drei Kronen, je 120 ms versetzt, `scale .4 → 1`, Feder `munter`. Das ist der ganze Unterschied, den man lesen kann.
- **0 bis 2,3 s:** Die Scheibe öffnet sich ganz, dreht zweimal herum, die Stücke fliegen auf 22 hinaus und rasten ein.
- **Sagt:** Mehr geht nicht.
- **Ohne Bewegung:** „Sieg“ und drei Kronen, 1,5 s lang.
- Kein Konfetti. In 306 Testmatches kam der Fall nicht vor, deshalb zuletzt bauen.

## 9. Niederlage und Unentschieden

- **0 bis 120 ms:** Die Uhr geht.
- **80 bis 280 ms:** „Niederlage“ erscheint, nur `opacity`.
- **Ab 900 ms:** Wechsel zu Start. Die Zahl rollt um eins zurück, das schwarze Stück wächst in 420 ms.
- Die Scheibe rührt sich nicht. Kein Wackeln, kein Rot, kein Zusammenfallen. Der Bot spielt gleich weiter, und genau so soll es sich anfühlen.
- **Unentschieden** ebenso, mit grauem Stück.
- **Sagt:** Vorbei, weiter geht es.
- **Ohne Bewegung:** Der Text steht 900 ms, dann Start.

## 10. Pause

- **Im laufenden Match** ändert sich nur der Text (Fund B2). Es ist ja noch keine Pause.
- **Pause in der Lobby:** Große Zahl und Linie gehen in 220 ms auf `opacity .55`, `raus`. Der Punkt wird zum Ring und steht. Heute pulst er weiter, als würde gearbeitet: `Busy` erscheint in jeder Phase außer „Gestoppt“ (`Start.tsx:170`).
- **Countdown** „Weiter in 12:40“ zählt ohne Bewegung.
- **Weiter:** 160 ms zurück auf volle Stärke, die Scheibe rückt ein Stück weiter.
- **Sagt:** Angehalten, nicht abgeschaltet.
- **Ohne Bewegung:** Die Blässe bleibt, sie wechselt nur hart.

## 11. Ziel erreicht

Hier zählt, welche Grenze gegriffen hat. Alle laufen heute durch dieselbe Stelle (`bot.rs:163`).

- **Gute Ziele** (Siege am Tag, gewonnene Trophäen): Die Scheibe rollt einmal herum, 360°, 900 ms, `raus`. Der Text kommt 10 px von unten in 220 ms, davor zeichnet sich ein Haken (SVG, 320 ms).
- **Neutrale Enden** (Matches am Tag, Spielzeit vorbei): nur der Text.
- **Schutzgrenzen** (Niederlagen in Folge, zu viele Niederlagen, zu wenige Trophäen): nur der Text, 160 ms, ohne Ton des Erfolgs.
- **Sagt:** Geschafft, für heute ist Schluss.
- **Ohne Bewegung:** Text mit fertigem Haken.

## 12. Serie

- **Ab drei Siegen in Folge,** nach dem Wechsel zu Start: Die letzten Stücke der Linie heben sich nacheinander 6 px und sinken zurück, je 260 ms, 60 ms versetzt, höchstens acht.
- Neben den Zählern steht „3 Siege in Folge“, solange die Serie hält. Zählung und Text gibt es schon (`Start.tsx:92`, `in_row_win`), bisher nur für Skins, die die Serie als große Zahl zeigen.
- **Niederlagen in Folge:** nichts, kein Text, keine Bewegung. Dafür gibt es die Grenze in den Einstellungen.
- **Sagt:** Gerade läuft es.
- **Ohne Bewegung:** nur der Text.
- **Last:** kurzer SVG-Moment, höchstens 700 ms.

## 13. Seitenwechsel

- Die Richtung stimmt seit heute: Nach rechts im Menü kommt die Seite von rechts. So lassen.
- **Zu langsam:** Die neue Seite wartet, bis die alte ganz weg ist, und beide brauchen gleich lang (`main.tsx:98`). Das sind 340 ms, bei `slide` und `zoom` 480 ms.
- **Stattdessen:** alte Seite 90 ms, nur `opacity`, `rein`. Neue Seite 180 ms, `raus`. Zusammen 270 ms.
- **Weg je Skin:** `rise` 10 px, `slide` 24 statt 56 px, `zoom` ab `.985` statt `.965`. `fade` und `none` bleiben. Die ganze Seite ist groß genug, dass ein kurzer Weg reicht.
- **Unterstrich:** bleibt, wie er ist (Feder `fest`).
- **Scheibe:** rollt ein Stück in dieselbe Richtung, 320 ms, `schritt`.
- **Dezember:** Die Kugel pendelt heute bei jedem Seitenwechsel 4,6 s (`ui.tsx:19`). 2,2 s reichen und kosten weniger als die Hälfte.
- **Reiter in den Einstellungen:** 160 ms, 12 px in Richtung des Reiters. Die Seite beginnt oben (Fund B13).
- **Sagt:** wo du bist und woher du kamst.
- **Ohne Bewegung:** sofortiger Wechsel.

## 14. Zahlenwechsel

| Anlass | Bewegung | Dauer |
| --- | --- | --- |
| Ein Match kommt dazu | Nur geänderte Ziffern rollen einen Schritt, bei Sieg nach oben, bei Niederlage nach unten | 420 ms, `raus` |
| Erste Anzeige, anderes Konto | Eine Umdrehung, je Stelle 60 ms später | 700 ms, `raus` |
| Früherer Tag | Überblenden | 180 ms |
| Kronen | Feder `weich`, gibt es schon | 360 ms |
| Wert in einem Zahlenfeld | 8 px in Richtung der Änderung; beim Gedrückthalten keine | 120 ms |
| Uhr, Prozent, Elixier, Countdown | keine | – |

Heute dreht jede Änderung zwei volle Runden und ist zusätzlich verwischt (`ticker.tsx:15`, `ticker.tsx:36`). Bei „von +3 auf +4“ sieht das nach Zufall aus, nicht nach einem Match mehr. Höchstens eine Runde, und keine Unschärfe: Sie muss für jedes Bild neu gerechnet werden, `transform` nicht.

## 15. Skinwechsel

- **0 bis 620 ms:** Der neue Skin breitet sich als Kreis vom Klick aus. Das ist seit heute gebaut und richtig so (`wear.ts:14`).
- **620 bis 940 ms, neu:** Die Scheibe rollt in ihrer neuen Farbe ein Stück weiter, 320 ms, `schritt`. Damit gehört auch dieser Moment ihr.
- **Klicks durchlassen:** Während der Kreis läuft, liegt sein Bild über der Seite und fängt Klicks ab. `::view-transition { pointer-events: none }` in `style.css` löst das. Wichtig, falls gerade ein Match läuft und jemand stoppen will.
- **Im Baukasten** beim Ziehen eines Reglers und bei „jeden Tag ein anderer“: keine Bewegung, der Skin gilt sofort.
- **Sagt:** dieselbe App, neues Kleid.
- **Ohne Bewegung:** sofortiger Wechsel, schon so gebaut.
- **Last:** `clip-path` ist hier die Ausnahme von der Regel. Er läuft einmal unter einer Sekunde und nur auf Wunsch.

## 16. Leere Zustände

- **Start ohne Matches:** Dort, wo später die Linie beginnt, zeichnet sich einmal die Grundlinie, `scaleX(0 → 1)` von links, 700 ms, `raus`. Links landet der Startpunkt mit Feder `munter`. Die Linie ist echt, es ist die Null. Keine Uhrzeiten, keine Beispielkurve.
- **Nach dem ersten Match:** Der Punkt läuft vom Anfang ans Ende des ersten Stücks, 700 ms.
- **Matches ohne Matches:** nichts bewegt sich.
- **Sagt:** Hier wächst sie.
- **Ohne Bewegung:** Grundlinie und Punkt stehen da.

## 17. Kleine Ansicht

- **Groß zu klein:** Inhalt 90 ms ausblenden, dann das Fenster ändern, dann den neuen Inhalt 140 ms einblenden, `translateY(6px → 0)`. Heute schrumpft erst das Fenster und danach wechselt der Inhalt (`main.tsx:84`). Einen Moment lang sieht man die große Seite in 400 × 176 px gequetscht.
- **Das Fenster selbst** nie animieren. Jeder Zwischenschritt wäre eine echte Größenänderung und ruckelt.
- **Turm:** wie Moment 5, mit `transform` statt Breite und Höhe (`Mini.tsx:14`).
- **Krone:** nur die Zahl, kein Flug.
- **Matchende:** Vier Sekunden lang steht „Sieg 1:0“ statt der Uhr, 200 ms Einblenden. Danach der Tagesstand.
- **Platz merken:** Die kleine Ansicht springt jedes Mal nach oben rechts (`app.rs:572`). Sie soll dort aufgehen, wo du sie zuletzt hingezogen hast.
- **Ohne Bewegung:** harter Wechsel, aber in derselben Reihenfolge.

## 18. Zwei Momente in der Einrichtung

- **Tippen aufs Handybild:** Das Bild ist anklickbar, zeigt es aber nicht: normaler Mauszeiger, keine Antwort, das nächste Bild kommt erst nach mindestens 600 ms (`Setup.tsx:23`). Stattdessen Handzeiger und ein Ring am Finger, `scale .4 → 1.6`, `opacity .5 → 0`, 320 ms.
- **Fertig:** Die Scheibe rollt zu (gibt es schon), danach Moment 16. Kein Extrabild.

## Hier passiert nichts

- **Uhr und Elixier:** kein Pulsieren in der letzten Minute, kein Blinken bei vollem Elixier. Der Text „seit 8 s voll“ reicht.
- **Türme unter Beschuss:** Der Balken wird kürzer, mehr nicht.
- **Fehler und Neustarts:** kein Wackeln, kein Blinken. Ein Fehler braucht einen Satz und einen Ausweg.
- **Zeigen auf die Linie, Tippen, Ziehen:** folgt sofort, ohne Nachlauf.
- **Listen und Zeilen:** kein gestaffeltes Hereinfliegen in den Einstellungen.
- **Hell und dunkel, Sprache:** harter Wechsel.
- **Hintergrund:** steht still, auch bei Skins mit Muster.
- **Symbol neben der Uhr:** nur orange oder grau.

---

# B) 25 Stellen, an denen Feinschliff fehlt

Die ersten acht sind mehr als Kosmetik: Dort sagt die App etwas Falsches oder tut nicht, was man erwartet.

### 1. Ein Doppelklick auf „Bot starten“ startet nicht
`Start.tsx:143` bis `Start.tsx:155`

**Stört:** Nach dem ersten Klick verschwindet der Startknopf, und an derselben Stelle steht „Sofort stoppen“. Bei 1200 px überdecken sich beide um fast 150 px (gemessen an `s-start.png` und `z3.png`). Der neue Zustand kommt nach etwa 80 ms, der zweite Klick eines Doppelklicks nach 150 bis 300 ms. Er trifft also den Stoppknopf.
**Stattdessen:** Der Knopf bleibt stehen und heißt „Startet“, 700 ms ohne Wirkung. Erst danach erscheint „Sofort stoppen“.

### 2. „Pause“ im Match stimmt nicht
`Match.tsx:52` und `Mini.tsx:19`

**Stört:** Nach dem Klick steht über der Uhr „Pause“, die Uhr läuft aber weiter und der Bot spielt. Er pausiert erst in der Lobby (`vision_runner.py:309`). Außerdem verschwindet dann der Hinweis auf volles Elixier.
**Stattdessen:** „Pause nach dem Match“; den Text gibt es schon in acht Sprachen (`tg_pause`). Der Knopf heißt „Doch weiterspielen“. „Pause“ steht erst da, wenn die Phase `paused` ist.

### 3. Ein gescheiterter Zeitplan-Start bleibt stumm und wird nie wiederholt
`app.rs:245`, `app.rs:254`, `bot.rs:300`

**Stört:** Ist MuMu um 14:00 nicht erreichbar, wird der Fehler nur gespeichert: keine Windows-Meldung, keine Nachricht aufs Handy. Und weil der Zeitplan nur ohne Fehler startet und nur ein Start von Hand den Fehler löscht, bleibt der Bot auch an allen folgenden Tagen aus.
**Stattdessen:** Meldung über `alert`, zwei weitere Versuche nach 5 und 15 Minuten, und jedes neue Zeitfenster beginnt ohne den alten Fehler. Mehr dazu in C7.

### 4. In der kleinen Ansicht kann der Startknopf nichts tun
`Mini.tsx:37`, `main.tsx:97`

**Stört:** Hat eine Grenze gegriffen, lehnt Rust den Start ab. Die große Seite bietet dafür „Trotzdem starten“, die kleine schickt immer `force: false`. Die Fehlermeldung sieht man auch nicht, denn `Toast` gibt es dort nicht. Dazu: Zwei schnelle Klicks auf Pause gelten als Doppelklick und öffnen das große Fenster (`Mini.tsx:17`).
**Stattdessen:** Dieselbe Logik wie auf Start, Tooltip „Trotzdem starten“. Meldungen ersetzen vier Sekunden lang die Kopfzeile. Knöpfe halten den Doppelklick auf.

### 5. Die Aufnahme wechselt mitten im Ansehen
`Matches.tsx:185`, `Matches.tsx:217`

**Stört:** Ohne eigene Auswahl zeigt die Seite immer das neueste Match. Endet das nächste, während du die Aufnahme ansiehst, schließt sie sich und öffnet sich mit dem neuen Match, an derselben Sekunde. Bei 127 s je Match passiert das ständig.
**Stattdessen:** „Aufnahme ansehen“ und jeder Klick auf die Kurve merken sich das Match (`choose(keyOf(r))`). Das neue erscheint nur als Strich im Streifen.

### 6. Beim Blättern in früheren Tagen wirft dich jedes Matchende zurück
`Start.tsx:105`

**Stört:** Nach jedem Match werden die Zahlen neu geladen, und die Seite springt auf heute.
**Stattdessen:** Nur beim Wechsel des Kontos zurücksetzen (`[b.id]`). Ein Knopf „Heute“ neben den Pfeilen, sobald man woanders ist. Ein Klick auf das Datum öffnet die Liste der Tage; heute braucht der Weg zu einem Tag vor zwei Monaten bis zu 60 Klicks.

### 7. Eine eingefrorene Uhr sieht aus wie eine laufende
`Match.tsx:21`, `store.ts:88`

**Stört:** Liest der Bot nichts mehr, bleibt der letzte Stand stehen, bis die Überwachung nach 180 s neu startet. Rust weiß schon nach 8 s, dass die Daten alt sind (`bot.rs:748`), die Oberfläche nutzt das nicht.
**Stattdessen:** Nach 8 s ohne neue Zeile: „Kein Bild seit 12 s“ statt „Match 3“, Uhr und Balken auf 40 %.

### 8. Drei endgültige Dinge gehen mit einem Klick
`Match.tsx:75` und `Mini.tsx:22`, `Settings.tsx:144`, `Settings.tsx:132`

**Stört:** „Sofort stoppen“ beendet den Bot mitten im Match, in der kleinen Ansicht liegt es nur 4 px neben den anderen Knöpfen. „Trennen“ löscht den API-Schlüssel, für den man eine Mail und einen Link brauchte. „Wirklich entfernen?“ bleibt scharf, bis man die Seite verlässt, und verrät nicht, dass ein laufendes Match dieses Kontos abbricht.
**Stattdessen:** Im Match fragt der Knopf 3 s lang „Match aufgeben?“, erst der zweite Klick stoppt. Trennen und Entfernen bekommen Rückgängig (C1). Die Frage erlischt nach 4 s und steht in `text-stop` statt in Orange: Orange auf Hell hat nur 2,7 : 1.

### 9. Uhrzeiten gelten schon halb getippt
`ui.tsx:172`, `Settings.tsx:65`, `Settings.tsx:70`

**Stört:** Wer in „14:00“ eine 21 tippt, speichert nach der ersten Ziffer 02:00. Bei eingeschaltetem Zeitplan kann der Bot dadurch starten. Beide Felder heißen für Vorleseprogramme „Zeitplan“. „Zeitfenster hinzufügen“ legt immer 20:00 bis 23:00 an; beim zweiten Mal liegen zwei gleiche Fenster aufeinander.
**Stattdessen:** Speichern beim Verlassen oder mit Enter, Escape stellt zurück. Namen „Anfang“ und „Ende“ (`day_from`, `day_to` gibt es). Ein neues Fenster kommt in die nächste freie Lücke, überlappende werden verschmolzen.

### 10. Ein falscher Spieler-Tag sieht gespeichert aus, „Prüfen“ schweigt
`ui.tsx:169`, `app.rs:412`, `Settings.tsx:122`

**Stört:** Rust lehnt den Tag ab, die Meldung verschwindet nach 5 s, der falsche Tag bleibt im Feld stehen. „Prüfen“ wartet bis zu 15 s auf den Server und zeigt so lange nichts.
**Stattdessen:** Das Feld bekommt einen Rand in `--stop`, darunter bleibt stehen: „In einem Tag kommen nur 0 2 8 9 P Y L Q G R J C U V vor.“ Der Knopf heißt „Prüft“ und ist gesperrt, das Ergebnis erscheint in der Zeile.

### 11. Bis zu 200 Klicks für eine Zahl
`ui.tsx:153`, `Settings.tsx:105`

**Stört:** „Nicht unter so viele Trophäen fallen“ geht in Hunderterschritten bis 20.000. Für 6.000 sind das 60 Klicks. Gedrückthalten und Eintippen gehen nicht. Die Knöpfe heißen für Vorleseprogramme nur „−“ und „+“.
**Stattdessen:** Gedrückthalten zählt nach 400 ms weiter und wird schneller. Klick auf die Zahl macht sie zum Eingabefeld. Pfeiltasten ein Schritt, Bild auf und ab zehn. Startwert ist die aktuelle Trophäenzahl minus 200, falls bekannt.

### 12. Menüs lassen sich nur halb mit der Tastatur bedienen
`ui.tsx:107`, `ui.tsx:122`

**Stört:** Pfeil nach unten öffnet nicht, Pos1, Ende und Anfangsbuchstaben tun nichts. Mit Tab läuft man aus dem Menü, und es bleibt offen. Es klappt immer nach unten auf, auch am unteren Rand der Seite.
**Stattdessen:** Pfeil öffnet, Pos1/Ende und Buchstaben springen, Tab schließt. Ist unten weniger Platz als nötig, klappt es nach oben auf.

### 13. Reiter der Einstellungen: Fokus daneben, Seite nicht oben
`fluid-tabs.tsx:129`, `shared.ts:52`, `Settings.tsx:247`

**Stört:** Die Leiste ist selbst ein unsichtbarer Halt, danach folgen sechs weitere. Nach einem Mausklick auf „Konten“ liegt der Fokus noch auf dem alten Reiter; der nächste Pfeil springt von dort. Und wer in „Handy“ nach unten rollt und zu „Bot“ wechselt, landet nicht oben, weil der Rollbereich beim Wechsel derselbe bleibt.
**Stattdessen:** Nur der gewählte Reiter ist erreichbar (`tabIndex` 0, sonst −1), die Leiste nicht. Beim Wechsel `scrollTop = 0`.

### 14. Die Aufnahme hält den Fokus nicht fest und gibt ihn nicht zurück
`Matches.tsx:162`

**Stört:** Tab führt aus der Aufnahme auf verdeckte Knöpfe dahinter. Nach dem Schließen ist der Fokus weg, und die Pfeiltasten tun nichts mehr.
**Stattdessen:** Der Rest der Seite bekommt `inert`. Beim Schließen geht der Fokus zurück auf „Aufnahme ansehen“.

### 15. Der Fokusring ist auf Hell zu schwach, in Listen fehlt er
`style.css:25`, `style.css:26`

**Stört:** Orange auf dem hellen Grund hat 2,7 : 1, empfohlen sind für solche Zeichen 3 : 1 (gerechnet). Im Matches-Streifen und in Menüs ist der Ring abgeschaltet; der Ersatz im Menü ist ein Grau von 6 %.
**Stattdessen:** Ring in `var(--ink)`, 2 px, Abstand 3 px. Im Streifen bekommt die weiße Pille den Ring, im Menü ein Grund von 12 %.

### 16. Die größte Bewegung der App ignoriert „weniger Bewegung“
`ticker.tsx:55`

**Stört:** Die Ziffernrollen laufen über `animate` auf einem einzelnen Wert. `MotionConfig` erreicht das nicht (nachgesehen in `motion-dom`), die Regel in `style.css` auch nicht. Wer in Windows die Animationen abschaltet, sieht die Rollen trotzdem 1,1 bis 1,6 s drehen.
**Stattdessen:** `useReducedMotion()` wie in `useGrow`, dann direkt `y.jump(digit)`.

### 17. Bei jedem Match wartet man 1,1 Sekunden auf die Turmfälle
`Matches.tsx:95`, `bar-chart.tsx:72`

**Stört:** Beim ersten Mal ist das schön. Wer mit den Pfeilen durch zehn Matches geht, wartet jedes Mal wieder. Der Streifen oben braucht bei jedem Besuch 2,3 s, bis der letzte Strich steht (250 + 39 × 35 + 700 ms).
**Stattdessen:** Einmal je Besuch in voller Länge, beim Blättern alles nach 150 ms. Der Streifen kommt in höchstens 600 ms, je Strich 6 ms versetzt.

### 18. 200 Matches am Tag: Linie zu dick, die meisten nicht erreichbar
`Start.tsx:57`, `Start.tsx:130`, `Matches.tsx:10`, `matches.rs:105`

**Stört:** Bei 200 Matches ist ein Schritt 5,3 px breit, bei 920 px nur 4 px, die Linie aber 5 px dick (gerechnet). Einzelne Siege verschwinden. Öffnen kann man nur die letzten 40 Matches; bei den anderen erscheint dasselbe Schild, nur der Mauszeiger bleibt ein Pfeil.
**Stattdessen:** Strichstärke `clamp(2, Schritt × 0.6, 5)`. `stats` liefert die Matches des gezeigten Tages, und der Streifen blättert in Vierzigern mit Mausrad und Pfeilen.

### 19. Mit 7 bis 11 Matches stehen zwei Daten übereinander
`Matches.tsx:44`

**Stört:** Verteilen sich die Matches auf zwei Tage, steht links „12. Dezember, 13:02“ und rechts „25. Dezember, 09:05“. Beide sind 138 px breit (mit der Schrift gemessen). Platz ist bei 1200 px erst ab 12 Matches, bei 920 px ab 15. Betroffen ist jeder neue Nutzer am zweiten Tag.
**Stattdessen:** Das rechte Datum erst zeigen, wenn beide mit 16 px Abstand passen. Sonst nur das linke.

### 20. Dieselbe Zahl, dieselbe Uhrzeit, zwei Schreibweisen
`Settings.tsx:122`, `Settings.tsx:126`, `Start.tsx:22`, `Start.tsx:72`

**Stört:** Start schreibt „6.512“, die Konten „6512 Trophäen“. Start schreibt „9:05“, Matches „09:05“. Das Schild an der Linie liest sich „12:26: −30“, mit zwei Doppelpunkten.
**Stattdessen:** Alle Zahlen durch `num`, am besten gleich in `t()`. Eine Funktion für Uhrzeiten, immer zweistellig. Das Schild: „−30 um 12:26“.

### 21. Was man abschreiben soll, lässt sich nicht markieren
`Settings.tsx:145`, `Settings.tsx:178`

**Stört:** Die Klasse `user-select-text` gibt es in Tailwind nicht, sie heißt `select-text`. Im gebauten CSS vom 24. Dezember fehlt sie. Also gilt `user-select: none` vom ganzen Fenster, auch für die IP-Adresse beim API-Schlüssel und den Befehl für Discord.
**Stattdessen:** `select-text`, und neben beiden ein Knopf „Kopieren“, der 1,5 s lang „Kopiert“ heißt. Auch Fehlertexte und der Bot-Ordner sollten markierbar sein.

### 22. Windows-Textgröße 150 % auf einem Laptop
`app.rs:522`, `Matches.tsx:195`, `Start.tsx:136`

**Stört:** Das Fenster wächst mit der Schrift, aber nur bis zum Bildschirmrand. Auf einem Full-HD-Laptop mit 150 % Anzeige und 150 % Text bleiben etwa 819 × 430 px für eine Seite, die ab 920 × 640 gestaltet ist (gerechnet). In Matches liegen dann rund 60 px unter dem Rand: Die Zeitachse der Kurve fehlt, und rollen kann man nicht. Auf Start beginnt die große Zahl bei 64 px, das Logo endet erst bei 78 px.
**Stattdessen:** `pt-[max(108px,15vh)]`, so macht es die Einrichtung schon. Unter 600 px Höhe bekommen Start, Match und Matches eine Mindesthöhe und werden rollbar.

### 23. Fehler ohne Ausweg, Meldungen ohne Gedächtnis
`Start.tsx:14`, `main.tsx:38`, `app.rs:133`

**Stört:** „MuMu oder ein Handy ist nicht erreichbar“ bietet „Einstellungen“ an. Dort landet man auf der Bot-Seite und muss selbst auf „Einrichtung“ kommen. „Zu viele Neustarts“ und „Der Bot ließ sich nicht starten“ bieten nichts. Meldungen verschwinden nach 5 s, die zweite ersetzt die erste, und bei offenem Fenster kommt derselbe Satz noch einmal von Windows.
**Stattdessen:** Der Knopf tut, was hilft: „Einrichtung prüfen“ bei MuMu, „Protokoll öffnen“ bei den anderen. Fehler bleiben 10 s und solange die Maus darauf liegt; mehrere warten hintereinander. Windows meldet nur, wenn Orange nicht vorne ist.

### 24. Viele Konten, lange Namen
`Head.tsx:16`, `Settings.tsx:124`, `Settings.tsx:125`, `app.rs:181`, `store.ts:59`

**Stört:** Der Name darf beliebig lang sein. Seit „Skins“ im Menü steht, schiebt er bei 920 px schon ab etwa 26 Zeichen das Menü nach rechts aus dem Rand (gerechnet). Im Kontomenü sieht man nicht, welcher Bot läuft. „Konto hinzufügen“ steht unter dem letzten Konto, bei sechs Konten nach rund 2.000 px. Neben der Uhr startet „Bot starten“ nur das erste Konto, „Nach dem Match stoppen“ stoppt aber alle. Beim ersten Wechsel zu einem Konto ist die Seite kurz leer, weil erst gewechselt und dann geladen wird.
**Stattdessen:** Höchstens 28 Zeichen, wie bei Skins. Im Kopf `max-w-[26vw]` mit Auslassung. Ein oranger Punkt vor jedem laufenden Konto. „Konto hinzufügen“ in die Überschrift. Neben der Uhr startet derselbe Knopf alle Konten, die er auch stoppt. Erst laden, dann wechseln.

### 25. Null Matches: zwei Seiten, die ins Leere führen
`Matches.tsx:196`, `Start.tsx:140`

**Stört:** Matches sagt „Noch keine Matches“ und bietet nichts an. Auf Start sind zwei Drittel der Seite leer, obwohl der Satz „wächst hier deine Linie“ genau dorthin zeigt (`z1.png`).
**Stattdessen:** In Matches ein Knopf „Bot starten“. Läuft der Bot schon, steht dort „Das erste Match läuft gerade“ mit einem Knopf zu Start. Auf Start die Grundlinie aus Moment 16.

---

# C) Acht Funktionen für mehr Komfort

Die Auswahl folgt einer Frage: Was fehlt jemandem, dessen Bot stundenlang allein spielt, oft nachts und mit MuMu im Vordergrund?

## C1. Rückgängig

**Warum hier:** Jede Änderung gilt sofort, es gibt kein „Speichern“. Ein versehentlich gelöschtes Konto oder ein getrennter API-Schlüssel ist heute verloren.
**Platz:** in der Meldung am unteren Rand, dazu überall Strg+Z. Kein eigener Knopf auf der Seite.
**Ablauf:**
1. Nur Folgenreiches zeigt eine Meldung: Konto entfernt, Verbindung getrennt, Zeitfenster gelöscht, Zeitplan aus, anderes Modell. Alles andere geht still, Strg+Z wirkt trotzdem.
2. Die Meldung bleibt 8 s, länger solange die Maus darauf liegt.
3. Mehrere Klicks auf dieselbe Zahl innerhalb von 1,5 s zählen als eine Änderung.

**Text:** „Konto 2 entfernt“ · Knopf „Rückgängig“ · danach „Konto 2 ist wieder da“. Bei Strg+Z: „Zurückgesetzt: Matches am Tag, 20“.
**Im Baukasten** gibt es Rückgängig samt Strg+Z schon (`Skins.tsx:309`). Dort behält es Vorrang, überall sonst gilt dieses hier.
**Umsetzung:** Rust merkt sich in `Settings::update` die letzten 20 Stände im Arbeitsspeicher. Das Fenster kann es nicht selbst, weil es Schlüssel und Token nie zu sehen bekommt.

## C2. Schnellsuche mit Schalter im Ergebnis

**Warum hier:** Rund 45 Einstellungen auf sechs Seiten, dazu die Skins. Strg+1 bis 4 wechselt schon die Seiten, findet aber nichts. „Wo stelle ich ein, dass er nach drei Niederlagen aufhört?“ hat heute keine Antwort außer Durchklicken.
**Platz:** Strg+K überall. In den Einstellungen zusätzlich ein leiser Knopf „Suchen“ rechts neben den Reitern, dort ist die halbe Zeile frei (`z2.png`). Es öffnet sich ein Feld in der Mitte, 560 px breit, mit höchstens sieben Treffern.
**Ablauf:**
1. Tippen: „niederl“.
2. Der Treffer ist die echte Zeile samt Regler: „Niederlagen in Folge“ mit Minus und Plus. Man ändert den Wert gleich dort. Enter springt zur Seite und hebt die Zeile einmal kurz hervor.
3. Auch Tage („12. Dezember“) und Befehle („Bot starten“, „Klein anzeigen“) sind Treffer. „Sofort stoppen“ nicht.

**Text:** Platzhalter „Einstellung, Tag oder Befehl“ · Fuß „Enter öffnet, Esc schließt“ · leer „Nichts gefunden. Versuch es mit einem anderen Wort.“
**Umsetzung:** Gesucht wird in `strings.json`, also sofort in acht Sprachen, dazu eine kurze Liste verwandter Wörter (Akku, leise, Nacht, Kennung).

## C3. Tastenkürzel, auch wenn MuMu vorne ist

**Warum hier:** Man schaut dem Bot in MuMu zu, nicht in Orange. Für eine Pause muss man heute das Fenster wechseln.
**Platz:** Einstellungen, App, Gruppe „Windows“: Schalter „Tastenkürzel überall“, zuerst aus. Eingeschaltet erscheinen drei Zeilen.
**Ablauf:**

| Kürzel | Wirkung |
| --- | --- |
| Strg+Umschalt+F9 | Pause nach dem Match, nochmal: weiterspielen |
| Strg+Umschalt+F10 | Nach dem Match stoppen |
| Strg+Umschalt+F11 | Klein oder groß anzeigen |

Zum Ändern klickt man das Kürzel an und drückt ein neues. Als Antwort steht die Wirkung zwei Sekunden in der Kopfzeile der kleinen Ansicht, sonst als Windows-Meldung.
**Text:** „Wirkt auch, wenn ein anderes Fenster vorne ist“ · „Drück jetzt dein Kürzel“ · „Dieses Kürzel benutzt schon ein anderes Programm.“
**Vorsicht:** Kein Strg+Alt. Das ist auf vielen Tastaturen dasselbe wie AltGr. „Sofort stoppen“ bekommt absichtlich kein Kürzel. Ohne neues Paket machbar: `RegisterHotKey` aus der vorhandenen `windows`-Bibliothek.

## C4. Sicherung der Einstellungen

**Warum hier:** Ist `settings.json` nicht lesbar, beginnt Orange ohne ein Wort mit den Grundeinstellungen, und die nächste Änderung überschreibt die alte Datei (`store.rs:97`). Konten, Schlüssel und Zeitplan sind dann weg. Die Datei liegt mit `Programm\daten` auf einem Laufwerk, das schon einmal Ärger gemacht hat.
**Platz:** Der wichtigste Teil ist unsichtbar. Dazu zwei Zeilen unter Einstellungen, App, Dateien.
**Ablauf:**
1. Bei jedem Start legt Orange eine Kopie nach `daten\sicherung`, eine pro Tag, sieben bleiben.
2. Ist die Datei beschädigt, lädt Orange die neueste Kopie und sagt es.
3. „Sicherung laden“ zeigt zuerst, was sich ändert, und fragt dann.

**Text:** „Einstellungen sichern“, darunter „Ohne Schlüssel und Token“ · „Sicherung laden“ · „Das ändert sich: Zeitplan an, 2 Zeitfenster, 1 Konto“ · Knöpfe „Übernehmen“ und „Abbrechen“ · „Die Einstellungen waren beschädigt. Es gilt der Stand vom 24. Dezember.“
**Vorsicht:** Die Datei zum Weitergeben enthält keine Schlüssel und keine Token. Die täglichen Kopien enthalten sie, sie liegen im selben Ordner wie das Original.

## C5. Während du weg warst

**Warum hier:** Der Bot spielt nachts. Neustarts, Pausen und das Ende stehen 5 s in einer Meldung, die niemand sieht. Morgens zeigt Start nur Siege und Niederlagen, nicht, warum um 3 Uhr Schluss war.
**Platz:** eine Zeile auf Start unter den Zählern. Sie erscheint, wenn das Fenster mindestens 30 Minuten nicht vorne war und etwas geschehen ist, und verschwindet nach dem Ansehen.
**Ablauf:** Klick auf „Ansehen“ öffnet die Liste, Zeile für Zeile mit Uhrzeit. Ein Match in der Liste öffnet dieses Match.
**Text:** „Seit 23:10 Uhr: 41 Matches, 9 Siege, 2 Neustarts“ · in der Liste „02:14 Unbekannter Bildschirm, Spiel startet neu“, „06:05 Spielzeit vorbei: 9 Siege, 30 Niederlagen“ · ohne Zwischenfälle „Alles lief durch.“
**Umsetzung:** `App::event` schreibt jede Meldung mit Uhrzeit in `events.jsonl`. Die Sätze gibt es schon in allen Sprachen, erfunden wird nichts.

## C6. Noch ein paar Matches, dann Schluss

**Warum hier:** Wie viele Matches es werden, lässt sich nur vor dem Start wählen (`bot.rs:289`). Abends will man sagen: noch fünf, dann aus.
**Platz:** Match-Seite. „Nach dem Match stoppen“ bekommt rechts denselben Pfeil wie „Bot starten“. Kein neues Element.
**Ablauf:**
1. Im Menü: „Nach diesem Match“, „Noch 3 Matches“, „Noch 5 Matches“, „Noch 10 Matches“. Darunter „Danach“ mit „Nichts“, „MuMu schließen“ und „PC ausschalten“.
2. Über der Uhr steht dann „Match 4 von 8“, der Text ist da. Der Knopf heißt „Doch weiterspielen“.
3. Beim Ausschalten zählt Orange 60 s herunter. Hat jemand in den letzten zwei Minuten Maus oder Tastatur benutzt, bleibt der PC an.

**Text:** „PC geht in 60 Sekunden aus“ · Knopf „Anlassen“ · „Du bist noch da, der PC bleibt an.“
**Vorsicht:** Ausgeschaltet wird nur nach einem geplanten Ende, nie nach einem Fehler. „PC ausschalten“ gilt für diesen einen Lauf und wird nicht gemerkt.

## C7. Der Zeitplan prüft vorher

**Warum hier:** Der Zeitplan ist für die Zeit gedacht, in der niemand zusieht. Gerade dort scheitert ein Start heute stumm (Fund B3).
**Platz:** Einstellungen, Zeiten: eine Zeile unter dem Tagesbalken.
**Ablauf:**
1. Zehn Minuten vor jedem Zeitfenster prüft Orange: Bot vollständig, MuMu installiert, Internet da, genug Speicher für die Aufnahmen, Spielversion bekannt.
2. Fehlt etwas, kommt sofort eine Nachricht von Windows und aufs Handy, solange noch Zeit ist.
3. „Jetzt prüfen“ macht dasselbe sofort, zum Beispiel vor dem Schlafengehen.

**Text:** „Nächster Start um 14:00 Uhr. Um 13:50 Uhr geprüft: alles bereit.“ · „Um 14:00 Uhr kann der Bot nicht starten: MuMu ist nicht erreichbar.“ · Knopf „Einrichtung prüfen“.
**Umsetzung:** `schedule()` läuft schon alle 10 s. MuMu wird beim Prüfen nicht gestartet.

## C8. Nachtruhe

**Warum hier:** Der Bot spielt, während man schläft, und nach jedem Match kommen ein Ton und eine Windows-Meldung (`store.ts:90`, `app.rs:153`). Bei gut zwei Minuten je Match sind das etwa 20 in der Stunde. Wer die Töne dafür abschaltet, vergisst sie am Morgen.
**Platz:** Einstellungen, App, Gruppe „Töne“, eine Zeile mit Schalter. Eingeschaltet erscheinen Anfang und Ende.
**Ablauf:** In dieser Zeit keine Töne und keine Windows-Meldungen. Aufs Handy kommt nur noch, was Hilfe braucht; die Ergebnisse stehen morgens in „Während du weg warst“.
**Text:** „Nachtruhe“, darunter „Keine Töne und Meldungen, der Bot spielt weiter“ · „22:00 – 07:00“.
**Umsetzung:** zwei Stellen, eine Abfrage.

**Knapp nicht dabei:** eine Aufnahme dauerhaft behalten (heute löscht Orange die älteste, sobald die eingestellte Zahl überschritten ist) und alle Konten gemeinsam starten. Beides lohnt sich, sobald jemand viele Aufnahmen oder Konten hat.

---

# Reihenfolge

1. **Zuerst die falschen Aussagen:** B1 bis B8. Fast alles kleine Eingriffe, und ohne sie wirkt jede Animation wie Farbe über einem Riss.
2. **Dann das tägliche Gefühl:** Match-Seite bis zum Ergebnis halten, Sieg und Niederlage, Takt der Suche, Zahlen ohne Schleudergang, Seitenwechsel. Dazu die eigene Abfrage für `live`.
3. **Dann der Komfort für nachts:** C7, C5, C8, C4.
4. **Danach:** C1, C2, C6, C3 und die übrigen Funde.
