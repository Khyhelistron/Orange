# Konten in der App: was `login.rs` anderen Modulen gibt

Steht in `app/src-tauri/src/login.rs`, sobald `test/bau-laeuft` weg ist. Die Form ist fest.

```rust
/// Was schiefgehen kann.
pub enum Failure {
    /// Der Dienst sagt nein: sein Wort ("conflict", "bad_code", …) und seine ganze Antwort (bei `conflict` steht darin `v`).
    No(String, Value),
    /// Zu schnell gefragt; so viele Sekunden warten.
    Slow(u64),
    /// Kein Netz, kein Dienst, unsinnige Antwort. Der Text ist nur fürs Protokoll.
    Down(String),
    /// Hier ist niemand mit einem Konto angemeldet (oder diese Fassung hat keinen Dienst).
    Out,
}
impl Failure { pub fn msg(&self) -> Msg }   // fertiger Satz für die Seite, bekannte Wörter als `login_<wort>`

pub fn ask(path: &str, body: Value) -> Result<Value, Failure>;      // POST /v2/<path>, Sitzung im Körper
pub fn ask_big(path: &str, body: Value) -> Result<Value, Failure>;  // ebenso, Sitzung in der Kopfzeile: nur sync/put und share/put
pub fn signed_in_account() -> bool;      // mit Konto angemeldet und gültig (nicht mit Einladung oder Tagescode)
pub fn account_name() -> Option<String>; // Benutzername; ändert er sich, ist es ein anderes Konto
```

- `path` ohne `/v2/`, also `ask("sync/list", json!({}))`. `session` wird selbst eingesetzt.
- Beide warten auf das Netz (15 s, bei `sync/` und `share/` 60 s): nie im Oberflächen-Thread und nie, während etwas gesperrt ist, das die Oberfläche braucht. Antworten bis 48 MB.
- Sagt der Dienst `bad_session`, `expired` oder `revoked`, kümmert sich `login.rs` selbst darum; einfach aufhören.
- Beim Abmelden oder Kontowechsel wird nichts gemeldet: vor jedem Durchgang `account_name()` vergleichen.

## Auf der Seite
- `state().login`: `on`, `required`, `ok`, `kind` (`account`, `invite`, `daily`), `name`, `discord` (bool), `latest` (nur wenn neuer), `old` (bool).
- Der Reiter „Mein Konto“ liegt in `app/src/Profile.tsx` (`Account.tsx` gibt es schon für den Supercell-Schlüssel). Für den Schalter „Sync“: die Komponente `Sync` aus `app/src/Sync.tsx` exportieren und in `Profile.tsx` an der Stelle `{/* Sync */}` einsetzen, als `<Row>` aus `ui.tsx`.

## Sync und Teilen (`sync.rs`, `Sync.tsx`)
- `SyncRow` aus `app/src/Sync.tsx` steht in `Profile.tsx`. Sie zeigt sich nur mit Konto.
- `state().sync`: `on`, `last` (Sekunden oder null), `busy`, `big` (so viele Skins passen nicht).
- Befehle: `sync_set {on}`, `share_put {skin}`, `share_get {code}`, `share_list`, `share_remove {code}`, `skin_open {id|null}` (dieser Skin wird gerade gebaut).
- Eine neue Einstellung in `store.rs` muss in `sync.rs` in `FIELDS` (geht zu den anderen PCs) oder in `STAYS` (bleibt hier). Sonst scheitert der Test `every_setting_is_either_sent_or_stays_for_a_reason`.

## Nachtrag
- `account_discord(what, args)`: Discord verbinden; bei Konten ohne Passwort auch `password`, `delete`, `totp/start`, `totp/off`, `recovery`. Holt das Ticket von `discord/confirm` selbst, die Seite sieht es nie.
- Nur Debug: `ORANGE_DISCORD_LOGIN` nennt die Anmeldeseite einer Attrappe (z. B. `http://127.0.0.1:8454/oauth2/authorize?nutzer=x`). Sie wird direkt gefragt, es geht kein Browser auf.

## Fehler melden (`report.rs`, `Bug.tsx`)
- Aus dem Protokoll geht nur mit, was die App kennt: Texte aus `strings.json` und die Liste `LINES`. Wer eine neue feste Zeile mit `log(…)` schreibt, trägt sie dort ein, Lücken als `{x}`. Sonst scheitert der Test `every_line_we_log_is_known`.
- Befehle: `report_look {note, fresh}` gibt genau den Text, der gesendet würde; `report_send {note, fresh}`.
- `sync_set {on, wipe}`: `wipe: true` beim Ausschalten löscht alles beim Dienst (`state().sync.wiping`, bis es erledigt ist). Zuerst werden die Einstellungen gelöscht: Daran merken andere PCs es, schalten sich aus und behalten alles (`gone`). `since` im Dokument `settings` ist das Zeichen für einen neuen Anfang.
- Matches: `matches:<Monat>:<Kennzeichen>`. Kennzeichen = `t` + 24 Zeichen SHA-256 aus festem Vorsatz und Spielerkürzel, ohne Kürzel `z` + Zufall (zieht um, sobald das Kürzel bekannt ist). Namen von Gegnern gehen nicht mit.

## Updates (`update.rs`)
- `state().update`: `version` (nur bei gültiger Unterschrift und höherer Version, sonst null), `at` (`""`, `load`, `wait`, `swap`), `part` (Prozent). Befehl `update_go`.
- Neben der exe liegen währenddessen `Orange.neu.teil`, `Orange.neu.exe`, `Orange.alt.exe`, `Orange.update.json`. `app::ready` meldet, dass die neue Fassung läuft; erst dann verschwindet die alte.
- `update::version()` statt `CARGO_PKG_VERSION`, wo es um „neuer oder älter“ geht. Nur Debug: `ORANGE_UPDATE_KEYS` (zwei öffentliche Schlüssel, hex) und eine angehängte Zeile `ORANGE-TEST 1.1.0` als Version.
