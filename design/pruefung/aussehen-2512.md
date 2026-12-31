# Orange, Prüfung von Aussehen und Bedienung, 25. Dezember

Vorzeitig auf Wunsch abgeschlossen. Was offen blieb, steht am Ende. Bilder liegen in `bewertung/pruefer/`. Wo „vermutet“ steht, ist der Fehler gesehen, die Ursache aber nicht nachgewiesen.

Gesamteindruck: Start, Matches, Skin-Galerie und Einstellungen sind in Hell und Dunkel ruhig, luftig und gut lesbar. Die Fehler sitzen in Menüs, in der Suche, in einer Zahlen-Animation und beim Scrollen.

## Hoch

### H1. Minuszeichen der großen Zahl rutscht nach oben
- **Wo:** Start, 1000×660, Skins Limette, Grapefruit und Arena.
- **Bilder:** `q_lime_1.png`, `q_grape_1.png`, `q_arena_1.png`. Zum Vergleich richtig: `q_blood_1.png`.
- **Zu sehen:** Das Minus steht über der 73, dicht unter dem Logo. Bei negativer Bilanz wirkt die wichtigste Zahl der App kaputt.
- **Ursache (vermutet):** Genau diese drei der zwölf Skins haben `home.count: "up"`. `.sign` in `style.css` richtet sich über `vertical-align` aus, das wirkt in einem Flex-Behälter nicht. Zu prüfen ist der Zweig „up“ in `Number.tsx`.
- **Behebung:** Zeichen in diesem Zweig in derselben Textzeile wie die Ziffern setzen oder dort eigens ausrichten. Danach alle fünf Zählarten mit Minus und Plus ansehen.

### H2. Menü „Darstellung“ ragt aus dem Fenster
- **Wo:** Start, 1000×660 und 920×640.
- **Bilder:** `j2.png`, `k1.png`, `k3.png`.
- **Gemessen:** Bei 1000×660 endet die Liste bei 698 px, bei 920×640 bei 687 px. „Ohne“ liegt außerhalb und ist mit der Maus nicht zu sehen. Bei 1200×800 passt alles.
- **Folge mit der Tastatur:** Die Taste Ende schiebt die ganze Startseite um 31 px nach oben, die große Zahl stößt ans Logo (`k1.png`).
- **Ursache:** `Pick` in `ui.tsx`, Funktion `show()`: Es klappt nur nach oben auf, wenn dort genug Platz ist. Passt es in keine Richtung, bleibt es unten in voller Höhe.
- **Behebung:** Richtung mit mehr Platz wählen und die Höhe auf diesen Platz begrenzen, die Liste scrollt dann in sich. `focus({ preventScroll: true })` benutzen und nur in der Liste scrollen.

## Mittel

### M1. Suche: gewählter Treffer bleibt abgeschnitten
- **Wo:** Einstellungen, Suche „pau“, 1000×660. **Bild:** `i1.png`.
- **Gemessen:** Nach viermal Pfeil runter liegt der Treffer bei 531 bis 623 px, die Liste endet bei 581 px, `scrollTop` bleibt 0.
- **Behebung:** `Find.tsx`: bei Änderung von `at` die Zeile mit `scrollIntoView({ block: "nearest" })` zeigen.

### M2. Suche: Tab verlässt das Fenster, Schließen verliert den Fokus
- **Wo:** wie M1. **Bild:** `i2.png` (Fokusring auf „Telegram“ hinter der Suche).
- **Gemessen:** Nach dem letzten Feld wandert Tab in die verdeckte Seite. Nach Esc liegt der Fokus auf `BODY`, nicht auf „Suchen“.
- **Ursache:** Der Hintergrund ist nicht gesperrt. Beim Fokus vermutet: `old` wird in `Find.tsx` erst gemerkt, wenn `autoFocus` schon gegriffen hat.
- **Behebung:** Hintergrund auf `inert` setzen, das alte Element vor dem Öffnen merken.

### M3. Matches: Hinweis verdeckt die Filter
- **Wo:** Matches, 1000×660, Maus auf einem Strich links. **Bild:** `p7.png`.
- **Zu sehen:** „Niederlage 0:3, 05:21“ liegt über „54 Niederlagen“.
- **Behebung:** `Bars` in `Matches.tsx`: Hinweis unter die Striche in die Zeile der Uhrzeiten setzen.

### M4. Einstellungen: Inhalt wird oben hart abgeschnitten
- **Wo:** Grenzen, 920×640, gescrollt. **Bild:** `f3_920x640.png`. Ebenso App bei 1200×800: `d5b.png`.
- **Zu sehen:** Halbe Zeilen und Knöpfe kleben direkt unter der Reiterleiste. Unten gibt es einen weichen Rand, oben nicht.
- **Behebung:** `Settings.tsx`, `mask-image` am Scrollbereich: oben denselben Verlauf, sobald gescrollt ist, dazu etwas Abstand zur Leiste.

### M5. „Weiche Linie“ zeigt die Pause als Spielzeit
- **Wo:** Start, 1000×660. **Bilder:** `m_soft.png`, `n_soft.png`, auch in Blutorange und Mitternacht.
- **Zu sehen:** Die Linie läuft durch die Pause weiter, alle anderen Kurven sind dort gepunktet. Bei positiver Bilanz ist auch die Fläche unter der Nulllinie gefärbt, die „0“ steht darin.
- **Behebung:** `Course` in `charts.tsx`: Linie an Pausen trennen und punkten, Fläche an der Nulllinie enden lassen.

## Klein

| Nr. | Wo | Fund | Bild | Behebung |
| --- | --- | --- | --- | --- |
| K1 | Start, Ring, ein Match | „1 Matches“ | `o5.png` | `Ring` in `charts.tsx`: Text mit Einzahl statt `nav_matches` |
| K2 | alle Menüs, Trefferliste der Suche | Markierte Zeile hat links etwa 6 bis 8 px Rand, rechts etwa 18 bis 20 px | `k3.png`, `h3.png` | `.scroll` in `style.css`: `scrollbar-gutter: stable` dort abschalten |
| K3 | Zeiten und Grenzen, 920×640 | „Preset sichern“ rutscht allein in die zweite Zeile und steht etwa 16 px eingerückt | `e2_920x640.png` | `Plans.tsx`: Knopf links bündig ausgleichen oder die Knöpfe enger setzen |
| K4 | Einstellungen, Matches | „Suchen“ und der rechte Tagespfeil enden etwa 10 px vor dem rechten Rand | `h1.png`, `o1.png` | negativen Rand rechts, wie es Start links schon macht |
| K5 | Konten | Ausgegrautes „Konto anlegen“ ist auf blassem Orange kaum lesbar | `e4_920x640.png` | kräftigere Schrift im gesperrten Zustand |
| K6 | Handy, Telegram an, kein Token | „Gekoppelt, Trennen“ steht unter den Schritten zum Einrichten. Die Testdaten haben eine Chat-Nummer ohne Token, im Alltag wohl selten | `h1.png` | `Messenger` in `Settings.tsx`: Zeile nur mit `token_set` zeigen |
| K7 | Start, Perlen mit drei Matches | Perlen oben links, die Endzeit weit weg ganz rechts unten | `n_beads.png` | Endzeit unter die letzte Perle |
| K8 | Start, Perlen, Stunden, Uhr, Ring | Die Zeichen neben „Siege“ und „Niederlagen“ sind schräge Striche, auch wenn die Darstellung Punkte oder Blöcke zeigt | `m_beads.png`, `m_ring.png` | Zeichen passend zur Darstellung |
| K9 | Matches, nur ein Match | Zwei gesperrte Pfeile ohne Nutzen | `o6.png` | bei einem Match weglassen |

**Einmal gesehen, nicht nachgestellt:** Nach dem Wechsel von Zitrone zu Grapefruit blieb die Logoscheibe dunkel statt rosa, auf Start und auf Matches (`q_grape_1.png`, `q_grape_2.png`). In der Galerie ist sie rosa. Verdacht: Die Scheibe übernimmt die neue Farbe nicht. Zuerst nachstellen.

## Als Erstnutzer
- **„Handy“ hat zwei Bedeutungen:** Der Reiter meint die Fernsteuerung, die Gruppe unter „Grenzen“ das Gerät, auf dem gespielt wird. Vorschlag: Reiter „Fernsteuerung“.
- **„Echtes Handy schonen“ mit zwei Unterzeilen** wird laut `LimitsTab` immer gezeigt. Wer nur MuMu nutzt, braucht es nicht. Vorschlag: nur bei echtem Gerät, `phone()` gibt es schon.
- **Zwei Wege:** Ohne Matches steht „Bot starten“ auf Start und auf Matches (`o3.png`, `o4.png`). Auf Matches reicht der Satz.
- **Die Darstellung „Uhr“** erklärt sich nicht von selbst: Siege zeigen nach außen, Niederlagen nach innen, und sie bleibt klein (`m_clock.png`).

## Ideen für jeden Tag
Vorschläge aus dem Gesehenen. Ob es Teile davon anderswo in der App schon gibt, wurde nicht vollständig geprüft.
1. Suche zeigt schon vor dem Tippen drei bis vier häufige Befehle, jetzt ist sie leer (`h2.png`).
2. Klick auf das Datum öffnet eine Liste der Tage, statt sich Tag für Tag zurückzuklicken.
3. Bei „Bot starten“ eine eigene Anzahl eintippen, jetzt gibt es nur 5, 10, 20 und 50.

## Geprüft
- Start und Matches bei 1000×660, 920×640 und 1440×900 in Hell, bei 1000×660 auch in Dunkel.
- Skin-Galerie bei 1000×660 (hell, dunkel) und 1440×900 (hell), nur der obere Teil.
- Alle sechs Reiter der Einstellungen in Hell bei 1000×660 und 920×640 aufgenommen und auf Überlappung gemessen. Angesehen: Zeiten, Grenzen und Konten bei 920×640, Bot bei 1000×660 und 1440×900, die übrigen bei 1200×800, vier Reiter bei 1440×900.
- Alle zwölf Skins auf Start und Matches bei 1000×660, mit eingestelltem hellen Thema.
- Alle acht Darstellungen mit 87 und mit 3 gezählten Matches, fünf davon auch mit 118, der Ring mit einem, dazu der leere Zustand.
- Menüs auf Start und die Suche, auch mit der Tastatur.

## Nicht geprüft
- Baukasten in allen Teilen, Teilen, eigene Skins, Skin-Datei ablegen.
- Laufendes Match, kleine Ansicht, Aufnahme ansehen, Pause und Stopp.
- Meldungen, Abwesenheitsliste, erster Start, Anmeldung, mehrere Konten, Ansicht mit Trophäen.
- Einstellungen in Dunkel (außer Bot), Discord, gekoppeltes Telegram, Zeitplan eingeschaltet.
- Dunkle Fassungen der Skins außer Orange, Skins bei anderen Größen.
- Reduzierte Bewegung, Flüssigkeit der Bewegungen, Tab-Reihenfolge außerhalb der Suche, andere Sprachen.
