"""Was alle Teile des Dienstes brauchen: Fehler, Codes und die Datenbank."""

import hashlib
import hmac
import os
import secrets
import sqlite3
import sys
from contextlib import closing, contextmanager

# Ohne Zeichen, die man verwechselt: 0/O, 1/I/L, 2/Z, 5/S, 8/B, U/V.
ZEICHEN = "ACDEFGHJKMNPQRTUWXY34679"
EINLADUNG_LAENGE = 16  # rund 73 Bit
MAX_GERAETENAME = 40


class Ablehnung(Exception):
    """Wird zu {"error": kennung}; `mehr` kommt als weitere Felder dazu."""

    def __init__(self, kennung, warten=0, **mehr):
        super().__init__(kennung)
        self.kennung = kennung
        self.warten = warten
        self.mehr = mehr


def feld(anfrage, name):
    wert = anfrage.get(name)
    if not isinstance(wert, str):
        raise Ablehnung("bad_request")
    return wert


def geraetename(anfrage):
    geraet = feld(anfrage, "device").strip()
    if not 1 <= len(geraet) <= MAX_GERAETENAME or not geraet.isprintable():
        raise Ablehnung("bad_request")
    return geraet


# --- Codes ---


def neuer_code(laenge=EINLADUNG_LAENGE):
    return "".join(secrets.choice(ZEICHEN) for _ in range(laenge))


def code_lesen(text):
    """Groß- und Kleinschreibung, Leerzeichen und Striche sind egal."""
    return "".join(z for z in text.upper() if z.isalnum())


def in_gruppen(code):
    return "-".join(code[i : i + 4] for i in range(0, len(code), 4))


def abdruck(geheimnis):
    return hashlib.sha256(geheimnis.encode("utf-8", "surrogatepass")).digest()


def gleich(a, b):
    return hmac.compare_digest(a.encode("utf-8", "surrogatepass"), b.encode("utf-8", "surrogatepass"))


# --- Datenbank ---

# Eine Stufe je Fassung. PRAGMA user_version sagt, wie viele eine Datenbank schon hat; der Dienst ohne
# Konten hat sie nie gesetzt (0), deshalb muss die erste Stufe auch auf vorhandene Tabellen passen.
# Neues kommt als weitere Stufe ans Ende, eine ausgelieferte wird nie mehr geändert.
STUFEN = [
    """
CREATE TABLE IF NOT EXISTS einladung (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    code_abdruck BLOB NOT NULL UNIQUE,
    gueltig_bis INTEGER NOT NULL,
    max_geraete INTEGER NOT NULL,
    gesperrt INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS geraet (
    sitzung_abdruck BLOB PRIMARY KEY,
    einladung INTEGER NOT NULL REFERENCES einladung,
    name TEXT NOT NULL,
    angemeldet INTEGER NOT NULL,
    zuletzt INTEGER NOT NULL,
    UNIQUE (einladung, name)
);
CREATE TABLE IF NOT EXISTS tagessitzung (
    sitzung_abdruck BLOB PRIMARY KEY,
    tag TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS einstellung (name TEXT PRIMARY KEY, wert TEXT NOT NULL);
INSERT OR IGNORE INTO einstellung VALUES ('tagescode', 'an');
""",
    """
CREATE TABLE konto (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    einladung INTEGER NOT NULL UNIQUE REFERENCES einladung,
    name TEXT NOT NULL UNIQUE,
    passwort TEXT,                        -- NULL: nur Discord
    wiederherstellung BLOB NOT NULL,
    discord_id TEXT UNIQUE,
    discord_name TEXT,
    totp BLOB,                            -- maskiert, siehe konten.maskieren
    totp_neu BLOB,                        -- gezeigt, aber noch nicht bestätigt
    totp_neu_bis INTEGER NOT NULL DEFAULT 0,
    totp_schritt INTEGER NOT NULL DEFAULT 0,  -- der letzte benutzte, damit kein Code zweimal gilt
    ablage TEXT NOT NULL UNIQUE,          -- zufällig; darunter liegen seine Daten in sync.db
    erstellt INTEGER NOT NULL
);
-- Sitzungen mit Rechten am Konto. Eine, die nur in `geraet` steht, entstand allein mit dem Code, vielleicht
-- durch jemand anderen. Eigene Tabelle statt einer Spalte, damit auch der Dienst ohne Konten noch läuft.
CREATE TABLE kontositzung (
    sitzung_abdruck BLOB PRIMARY KEY REFERENCES geraet ON DELETE CASCADE,
    konto INTEGER NOT NULL REFERENCES konto ON DELETE CASCADE
);
CREATE INDEX kontositzung_konto ON kontositzung (konto);
CREATE TABLE ticket (
    abdruck BLOB PRIMARY KEY,
    bis INTEGER NOT NULL,
    geraet TEXT NOT NULL,
    discord_id TEXT NOT NULL,
    discord_name TEXT NOT NULL,
    konto INTEGER REFERENCES konto ON DELETE CASCADE,  -- NULL: für register, sonst fehlt nur noch totp
    fehler INTEGER NOT NULL DEFAULT 0
);
""",
    """
-- Gesetzt: bestätigt nur in dieser Sitzung noch einmal, wem das Konto gehört (discord/confirm).
ALTER TABLE ticket ADD COLUMN sitzung BLOB REFERENCES geraet ON DELETE CASCADE;
""",
    """
-- Wie viele Anmeldungen mit dem Tagescode eine Adresse (und ihr /24) an einem Tag schon hatte.
CREATE TABLE tagessitzung_schluessel (
    art TEXT NOT NULL,
    schluessel TEXT NOT NULL,
    tag TEXT NOT NULL,
    anzahl INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (art, schluessel, tag)
);
""",
]

# Eigene Datei: Die Sicherung der Anmeldung bleibt klein, und Schreiben hier hält keine Anmeldung auf.
STUFEN_SYNC = [
    """
CREATE TABLE stand (ablage TEXT PRIMARY KEY, v INTEGER NOT NULL);  -- letzte vergebene Nummer
CREATE TABLE dokument (
    ablage TEXT NOT NULL,
    name TEXT NOT NULL,
    v INTEGER NOT NULL,
    groesse INTEGER NOT NULL,
    daten BLOB,                           -- NULL: gelöscht
    PRIMARY KEY (ablage, name)
);
CREATE TABLE geteilt (
    code TEXT PRIMARY KEY,
    ablage TEXT NOT NULL,
    name TEXT NOT NULL,
    erstellt INTEGER NOT NULL,
    geladen INTEGER NOT NULL DEFAULT 0,
    groesse INTEGER NOT NULL,
    abdruck BLOB NOT NULL,
    daten BLOB NOT NULL,
    UNIQUE (ablage, abdruck)
);
""",
    """
CREATE TABLE bericht (
    nr INTEGER PRIMARY KEY AUTOINCREMENT,
    einladung INTEGER NOT NULL,
    ablage TEXT,                          -- NULL: noch ohne Konto
    erstellt INTEGER NOT NULL,
    text TEXT NOT NULL
);
""",
    """
-- Daten, zu denen es kein Konto gibt, und seit wann das aufgefallen ist (konten.nachraeumen).
CREATE TABLE verwaist (ablage TEXT PRIMARY KEY, seit INTEGER NOT NULL);
""",
]


def anlegen(daten):
    """Legt an, was noch fehlt, und gibt den Schlüssel des Tagescodes zurück."""
    stufen_nehmen(daten, "anmeldung", STUFEN)
    stufen_nehmen(daten, "sync", STUFEN_SYNC)
    datei = daten / "tagesschluessel"
    with datenbank(daten) as db:  # nur einer zur Zeit
        if not datei.exists():
            if db.execute("SELECT 1 FROM konto WHERE totp IS NOT NULL").fetchone():
                sys.exit(f"{datei} fehlt. Bitte die eigene Kopie zurücklegen: {OHNE_SCHLUESSEL}")
            sicher_schreiben(datei, secrets.token_hex(32))
    try:
        schluessel = bytes.fromhex(datei.read_text())
    except ValueError:
        schluessel = b""
    if len(schluessel) != 32:
        sys.exit(f"{datei} ist beschädigt. Bitte die eigene Kopie zurücklegen: {OHNE_SCHLUESSEL}")
    return schluessel


OHNE_SCHLUESSEL = "Ohne sie gelten die zweiten Faktoren aller Konten nicht mehr (siehe README)."


def sicher_schreiben(datei, text):
    """Ganz oder gar nicht, auch wenn die Platte voll ist oder der Strom ausfällt."""
    neu = datei.with_name(datei.name + ".neu")
    try:
        with neu.open("w") as f:
            f.write(text)
            f.flush()
            os.fsync(f.fileno())
        neu.replace(datei)
    except OSError:
        neu.unlink(missing_ok=True)
        raise


def stufen_nehmen(daten, name, stufen):
    db = sqlite3.connect(daten / f"{name}.db", timeout=10, isolation_level=None)
    try:
        stand = db.execute("PRAGMA user_version").fetchone()[0]
        kopie = daten / "sicherung" / f"vor-stufe-{stand + 1}-{name}.db"
        leer = not db.execute("SELECT count(*) FROM sqlite_master").fetchone()[0]
        if stand < len(stufen) and not leer and not kopie.exists():
            # Für den Fall, dass man zurück muss.
            kopie.parent.mkdir(exist_ok=True)
            with closing(sqlite3.connect(kopie)) as ziel:
                db.backup(ziel)
        while (stand := db.execute("PRAGMA user_version").fetchone()[0]) < len(stufen):
            # Jede Stufe ganz oder gar nicht. Dienst und orange-admin können zugleich hier sein.
            db.execute("BEGIN IMMEDIATE")
            if db.execute("PRAGMA user_version").fetchone()[0] == stand:
                for befehl in befehle(stufen[stand]):
                    db.execute(befehl)
                db.execute(f"PRAGMA user_version = {stand + 1}")
            db.execute("COMMIT")
    finally:
        db.close()


def befehle(text):
    """Einzeln, denn executescript() würde den offenen Vorgang vorher abschließen."""
    befehl = ""
    for zeile in text.splitlines(keepends=True):
        befehl += zeile
        if sqlite3.complete_statement(befehl):
            yield befehl
            befehl = ""


def datenbank(daten, lesen=False, sync=False):
    """Ein Vorgang: ganz oder gar nicht, und nie zwei zugleich. Darin nie rechnen oder ins Netz gehen.

    Mit `lesen` darf nichts geschrieben werden, dafür geht es auch bei voller Platte und hält niemanden auf.
    Nur dann gibt es mit `sync` auch die Tabellen aus sync.db dazu: Ein Vorgang, der in beide schreibt,
    ließe jede Anmeldung auf den Sync warten.
    """
    assert lesen or not sync
    return vorgang(daten / "anmeldung.db", daten / "sync.db" if sync else None, lesen)


def syncdatenbank(daten, lesen=False):
    """Nur sync.db, die Tabellen heißen auch hier `sync.…`."""
    return vorgang(":memory:", daten / "sync.db", lesen)


@contextmanager
def vorgang(haupt, sync, lesen):
    db = sqlite3.connect(haupt, timeout=10, isolation_level=None)
    db.row_factory = sqlite3.Row
    try:
        if sync:
            db.execute("ATTACH ? AS sync", [str(sync)])
        db.execute("PRAGMA foreign_keys = ON")
        db.execute("PRAGMA secure_delete = ON")  # Gelöschtes steht danach auch nicht mehr in der Datei
        if lesen:
            db.execute("PRAGMA query_only = ON")  # ein Versehen soll scheitern, nicht heimlich schreiben
        db.execute("BEGIN" if lesen else "BEGIN IMMEDIATE")
        with db:
            yield db
    finally:
        db.close()
