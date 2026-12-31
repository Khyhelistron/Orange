# Befund: Der Bot hört in verlorenen Matches auf zu spielen

Gefunden am 22.12.2026 beim Bau der Match-Ansicht. Geprüft an den echten Daten vom 12.12.2026 (Modell `hog26-specialist2.pt`).

| Ergebnis | Matches mit Aufzeichnung | letzte Karte vor dem Ende (Median) | mindestens 30 s ohne Karte |
|---|---|---|---|
| Niederlage | 24 | 47 s | 17 |
| Unentschieden | 3 | 30 s | 2 |
| Sieg | 3 | 2 s | 0 |

Beispiel 20:40 Uhr: letzte Karte 53 Sekunden vor Schluss. Danach 10 Elixier, vier Karten auf der Hand, der Gegner greift an, der Bot legt nichts mehr.

**Was es nicht ist:** kein Absturz, kein verfehlter Tipp, keine abgelehnte Beobachtung (0 Treffer in allen 14 letzten Protokollen).
**Was es ist:** Das Modell entscheidet selbst immer wieder „no action“ (`auto52.log`, zum Beispiel 533-mal hintereinander).

Die Notbremse in `vision_runner.py` (nach 6 s bei vollem Elixier etwas spielen) greift nur mit Vorausrechnen (`LA`). Ob sie hilft, lässt sich noch nicht sagen: Es gibt nur 4 Matches damit.

Ideen: im Training volles Elixier bei Rückstand bestrafen, oder die Notbremse auch ohne Vorausrechnen zulassen und 20 Matches vergleichen.

## Außerdem: Text in den Aufnahmen

Der Bot schreibt in jedes gespeicherte Bild seine Messwerte (`DBG.draw(...)` in `vision_runner.py`, ganz am Ende der Schleife). In „Aufnahme ansehen“ stört das. Vorschlag: Wenn `RECORD_DIR` gesetzt ist, das Bild `im` ohne `DBG.draw` speichern. Die Werte stehen ohnehin in `trace.jsonl`, und die App zeigt sie neben dem Bild.
