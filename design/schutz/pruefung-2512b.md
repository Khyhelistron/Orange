# Prüfung vom 25.12., zweiter Teil

Geprüft: Dienst (`server/`), `login.rs`, `discord_login.rs`, `sync.rs`, `skins.rs`, `update.rs`, `report.rs`, `guard.rs`, `remote.rs`, `store.rs`. Alles nur auf diesem PC, mit Wegwerfdaten. Der echte Server wurde nicht angesprochen. Alle Funde zu Dienst und Konten mit Beleg stehen in `befunde-server.md`.

## In der App behoben

| Schwere | Fund | Beleg | Lösung |
|---|---|---|---|
| mittel | `ORANGE_DATA_DIR` galt auch in der fertigen Fassung: Ein fremder Starter konnte Orange andere Daten unterschieben. | Code von `store.rs`; der Quelltest hatte dafür eine Ausnahme | Gilt nur noch in Debug-Fassungen. Tests `a_debug_version_takes_the_folder_of_the_test`, `the_source_keeps_to_the_rules` (ohne Ausnahme) |
| niedrig | Der Kopplungscode und die Bremse hingen an der PC-Uhr: Eine zurückgestellte Uhr hielt den Code länger gültig. | Code von `remote.rs` | Eigene Uhr, die nur vorwärts läuft. Test `the_clock_of_this_computer_does_not_matter` |

Dass die fertige Fassung die Variable nicht mehr beachtet, zeigen Code und Quelltest. An einer fertig gebauten Fassung ist es nicht ausprobiert.

## Offen

| Schwere | Fund | Lösung |
|---|---|---|
| hoch | `test/dauertest.ps1` startet die fertige Fassung. Die benutzt immer die echten Einträge im Windows-Tresor (`safe.rs`) und darf den PC ausschalten (`app.rs`). | Vor dem nächsten Dauertest auf `target\debug\orange.exe` umstellen |
| mittel | Der Update-Schlüssel braucht eine Sicherung (U1) | `python test/update.py exportieren DATEI`, Passwort gibt der Besitzer ein |
| niedrig | Reines Discord-Konto lässt sich nach Ablauf der Einladung nicht löschen (C21) | zwei Stellen in `discord_bestaetigen`, siehe `befunde-server.md` |
| niedrig | Kein Ersatzschlüssel für Updates (U2) | vor der ersten Weitergabe einen zweiten öffentlichen Schlüssel einbauen |
| offen | Das echte Discord ist nicht ausprobiert (A13, C15) | beim Einrichten einmal mit falschem `verifier` und einmal richtig anmelden |

## Tests

- App: `cargo test --lib` um 23:49 mit 135 bestanden, 0 fehlgeschlagen, 2 übersprungen.
- Dienst: 176 von 176 in Ubuntu 24.04 (Kopie von 23:49).
- `haertung.ps1` (Debug-Fassung) besteht nicht, die Funde darin sind aber keine Lücken:
  - „Befehl aus einer Gruppe läuft nicht“ schlug einmal fehl. In zwölf Wiederholungen startete der Bot nie. Dazwischen kam einmal der normale Tagesbericht: Er ist ab 22 Uhr fällig, und der Test zählt jede Nachricht. Vermutlich gilt das auch für „Alter Befehl“. → im Test `report.enabled` ausschalten.
  - „Das Fenster sagt es“ schlug in zwei von drei Läufen fehl, Ursache nicht geklärt. Vermutung: Die Meldung kommt, bevor der Test zuhört.
  - Der Teil „einrichtung“ lief nicht, weil Port 9348 von einem anderen Lauf belegt war.
