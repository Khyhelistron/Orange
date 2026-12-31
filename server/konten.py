"""Nutzerkonten: anlegen, anmelden, Passwort, Discord, zweiter Faktor, Geräte.

Jeder Weg bekommt einen `Vorgang` (dienst.py). Gerechnet und bei Discord gefragt wird nie, solange
die Datenbank offen ist: kurz lesen, rechnen, dann in einem neuen Vorgang alles noch einmal prüfen
und schreiben.
"""

import base64
import hashlib
import hmac
import re
import secrets
import sqlite3
import threading
import unicodedata
from contextlib import contextmanager
from datetime import UTC, datetime, timedelta
from urllib.parse import quote

from ablage import belegt, daten_loeschen
from grund import Ablehnung, abdruck, code_lesen, datenbank, feld, geraetename, gleich, neuer_code, sicher_schreiben, syncdatenbank

OHNE_NETZ = 3 * 86400  # so lange gilt eine Anmeldung auf dem PC ohne Nachfrage

# 32 MB und je nach Rechner 0,2 bis 0,5 Sekunden je Passwort.
SCRYPT = (2**15, 8, 3)
SCRYPT_SPEICHER = 64 * 1024 * 1024
ZUGLEICH = 2
WARTESCHLANGE = 16
WARTEN_HOECHSTENS = 5

PASSWORT_MIN, PASSWORT_MAX = 10, 128
# Nur solche, die lang genug wären; dazu kommt alles, was aus ein, zwei Zeichen besteht.
HAEUFIG = frozenset(
    """
    1234567890 12345678910 123456789a 0123456789 9876543210 1234567891 123456789q 12345678901
    123123123123 1234512345 1122334455 1q2w3e4r5t 1q2w3e4r5t6y 1qaz2wsx3edc qwertyuiop qwertzuiop
    qwerty1234 qwertz1234 qwerty12345 qwertz12345 qwerty123456 qwertz123456 1234qwerasdf asdfghjklö
    asdfghjkl1 password12 password123 password1234 password12345 passwort12 passwort123 passwort1234
    passwort12345 iloveyou12 iloveyou123 letmein123 welcome123 willkommen willkommen1 willkommen123
    administrator admin12345 admin123456 geheim1234 geheim12345 hallo12345 hallo123456 abc1234567
    abcd123456 abcdefghij abcdefghijk a123456789 q123456789 sonnenschein sonnenschein1 schalke04
    schatz1234 changeme123 superman123 football123 fussball123 dragon1234 monkey1234 princess123
    clashroyale clashroyale1 clashroyale123 clash12345 supercell1 supercell123 orange1234 orange12345
    orange123456 minecraft1 minecraft123 pokemon123 starwars123 internet123 computer123 michael123
    """.split()
)

NAME = re.compile(r"[a-z0-9_-]{3,20}")
TICKET_GILT = 600
BESTAETIGUNG_GILT = 300
TICKET_VERSUCHE = 5
TICKETS_JE_DISCORD = 5
TOTP_ZEIGEN = 900  # so lange kann ein gezeigtes Geheimnis bestätigt werden
TOTP_TAKT = 30
VERWAIST_BLEIBT = 30 * 86400


# --- Einladung und Gerät ---


def einladung_pruefen(einladung, jetzt):
    if einladung["gesperrt"]:
        raise Ablehnung("revoked")
    if einladung["gueltig_bis"] <= jetzt:
        raise Ablehnung("expired")


def einladung_antwort(einladung, jetzt, konto=False):
    bis = min(jetzt + OHNE_NETZ, einladung["gueltig_bis"])
    return {"kind": "account" if konto else "invite", "valid_until": bis, "server_time": jetzt}


def geraet_anmelden(db, einladung, geraet, jetzt, konto=None):
    """Belegt einen Platz der Einladung und gibt das neue Sitzungszeichen zurück."""
    # Gleicher Gerätename heißt gleicher PC (neu installiert, Antwort verloren): alte Sitzung ersetzen.
    db.execute("DELETE FROM geraet WHERE einladung = ? AND name = ?", [einladung["id"], geraet])
    belegt = db.execute(
        "SELECT count(*) FROM geraet WHERE einladung = ?", [einladung["id"]]
    ).fetchone()[0]
    if belegt >= einladung["max_geraete"]:
        raise Ablehnung("too_many_devices")
    sitzung = secrets.token_urlsafe(32)
    db.execute(
        "INSERT INTO geraet (sitzung_abdruck, einladung, name, angemeldet, zuletzt) VALUES (?, ?, ?, ?, ?)",
        [abdruck(sitzung), einladung["id"], geraet, jetzt, jetzt],
    )
    if konto:
        db.execute("INSERT INTO kontositzung VALUES (?, ?)", [abdruck(sitzung), konto])
    return sitzung


def einladung_von(db, konto):
    return db.execute("SELECT * FROM einladung WHERE id = ?", [konto["einladung"]]).fetchone()


def anmelden(db, konto, geraet, jetzt):
    """Der letzte Schritt aller Anmeldungen am Konto."""
    einladung = einladung_von(db, konto)
    einladung_pruefen(einladung, jetzt)
    sitzung = geraet_anmelden(db, einladung, geraet, jetzt, konto["id"])
    antwort = einladung_antwort(einladung, jetzt, konto=True)
    return {"session": sitzung, "username": konto["name"]} | antwort


def konto_der_sitzung(db, sitzung, jetzt, auch_abgelaufen=False):
    konto = db.execute(
        "SELECT k.* FROM kontositzung s JOIN konto k ON k.id = s.konto WHERE s.sitzung_abdruck = ?",
        [sitzung],
    ).fetchone()
    if not konto:
        # Gültig, aber ohne Konto: Die App soll diese Sitzung deshalb nicht wegwerfen.
        ohne = db.execute(
            "SELECT 1 FROM geraet WHERE sitzung_abdruck = :s"
            " UNION ALL SELECT 1 FROM tagessitzung WHERE sitzung_abdruck = :s",
            {"s": sitzung},
        ).fetchone()
        raise Ablehnung("use_account" if ohne else "bad_session")
    if not auch_abgelaufen:
        einladung_pruefen(einladung_von(db, konto), jetzt)
    return konto


# --- Name und Passwort ---


def name_lesen(anfrage):
    """Klein geschrieben, oder None, wenn es so keinen geben kann."""
    name = feld(anfrage, "username").strip()
    # Erst ASCII, denn auch das Kelvin-Zeichen wird klein zu „k“.
    name = name.lower() if name.isascii() else ""
    return name if NAME.fullmatch(name) else None


def passwort_lesen(anfrage, feldname="password"):
    try:
        return unicodedata.normalize("NFC", feld(anfrage, feldname)).encode()
    except UnicodeEncodeError:  # halbes Zeichen
        raise Ablehnung("bad_request") from None


def passwort_pruefen(passwort, name):
    text = passwort.decode()
    klein = text.lower()
    if not PASSWORT_MIN <= len(text) <= PASSWORT_MAX:
        raise Ablehnung("weak_password")
    if klein == name or klein in HAEUFIG or len(set(klein)) <= 2:
        raise Ablehnung("weak_password")


class Rechner:
    """scrypt, höchstens zwei zugleich: Mehr passt nicht in den Speicher des Dienstes."""

    def __init__(self):
        self.plaetze = threading.BoundedSemaphore(ZUGLEICH)
        self.sperre = threading.Lock()
        self.wartende = 0

    @contextmanager
    def platz(self):
        with self.sperre:
            if self.wartende >= WARTESCHLANGE:
                raise Ablehnung("slow_down", WARTEN_HOECHSTENS)
            self.wartende += 1
        try:
            frei = self.plaetze.acquire(timeout=WARTEN_HOECHSTENS)
        finally:
            with self.sperre:
                self.wartende -= 1
        if not frei:
            raise Ablehnung("slow_down", WARTEN_HOECHSTENS)
        try:
            yield
        finally:
            self.plaetze.release()

    def scrypt(self, passwort, salz, n, r, p):
        with self.platz():
            return hashlib.scrypt(passwort, salt=salz, n=n, r=r, p=p, maxmem=SCRYPT_SPEICHER, dklen=32)

    def neu(self, passwort):
        salz = secrets.token_bytes(16)
        n, r, p = SCRYPT
        return f"{n}:{r}:{p}:{salz.hex()}:{self.scrypt(passwort, salz, n, r, p).hex()}"

    def stimmt(self, passwort, gespeichert):
        """Rechnet ohne gespeichertes Passwort genauso lange."""
        if len(passwort) > 4 * PASSWORT_MAX:
            passwort = b""
        if gespeichert is None:
            self.scrypt(passwort, bytes(16), *SCRYPT)
            return False
        n, r, p, salz, wert = gespeichert.split(":")
        gerechnet = self.scrypt(passwort, bytes.fromhex(salz), int(n), int(r), int(p))
        return hmac.compare_digest(gerechnet, bytes.fromhex(wert))


@contextmanager
def bestaetigt(v, auch_abgelaufen=False):
    """Hier sitzt wirklich, wem das Konto gehört: Das Passwort stimmt oder, wenn es keines hat, das Ticket
    aus discord/confirm. Liefert die offene Datenbank und das Konto."""
    konto = v.konto_lesen(auch_abgelaufen)
    if konto["passwort"] is not None:
        passwort = passwort_lesen(v.anfrage)
        with v.nur_konto(konto["id"]):
            if not v.dienst.rechner.stimmt(passwort, konto["passwort"]):
                raise Ablehnung("bad_login")
    with v.db() as db:
        jetzt = v.konto(db, auch_abgelaufen)
        if jetzt["passwort"] != konto["passwort"]:  # währenddessen geändert
            raise Ablehnung("bad_login")
        if jetzt["passwort"] is None:
            bestaetigung_einloesen(v, db, jetzt)
        yield db, jetzt


# --- Zweiter Faktor (RFC 6238, SHA-1, 6 Ziffern, 30 Sekunden) ---


def totp_code(geheimnis, schritt):
    zahl = hmac.digest(geheimnis, schritt.to_bytes(8), "sha1")
    ab = zahl[-1] & 15
    return f"{(int.from_bytes(zahl[ab : ab + 4]) & 0x7FFFFFFF) % 1_000_000:06}"


def totp_schritt(geheimnis, code, jetzt, zuletzt):
    """Der Zeitschritt, zu dem der Code gehört, oder None. Nur spätere als `zuletzt` gelten."""
    code = "".join(code.split())
    schritt = jetzt // TOTP_TAKT
    passend = [s for s in (schritt - 1, schritt, schritt + 1) if gleich(totp_code(geheimnis, s), code)]
    return max((s for s in passend if s > zuletzt), default=None)


def maskieren(v, daten, salz):
    """Das Geheimnis muss lesbar sein. Damit eine Sicherung allein nicht reicht, steckt darin der
    Schlüssel aus der Datei `tagesschluessel`, die in keiner Sicherung liegt."""
    maske = hmac.digest(v.dienst.tagesschluessel, b"totp" + salz, "sha256")
    return bytes(a ^ b for a, b in zip(daten, maske))


def verbergen(v, geheimnis):
    salz = secrets.token_bytes(16)
    return salz + maskieren(v, geheimnis, salz)


def lesbar(v, gespeichert):
    return maskieren(v, gespeichert[16:], gespeichert[:16])


def totp_pruefen(v, db, konto):
    """Ohne zweiten Faktor passiert nichts."""
    if konto["totp"] is None:
        return
    code = v.anfrage.get("totp")
    if code is None or code == "":
        raise Ablehnung("totp_needed")
    with v.nur_totp(konto["id"]):
        schritt = totp_schritt(
            lesbar(v, konto["totp"]), feld(v.anfrage, "totp"), v.jetzt, konto["totp_schritt"]
        )
        if schritt is None:
            raise Ablehnung("bad_totp")
    db.execute("UPDATE konto SET totp_schritt = ? WHERE id = ?", [schritt, konto["id"]])


# --- Tickets: von Discord schon geprüft, aber noch nicht angemeldet ---


def ticket_neu(db, wer, geraet, jetzt, konto=None, sitzung=None):
    db.execute("DELETE FROM ticket WHERE bis <= ?", [jetzt])
    db.execute(
        "DELETE FROM ticket WHERE discord_id = :d AND rowid NOT IN (SELECT rowid FROM ticket"
        " WHERE discord_id = :d ORDER BY bis DESC, rowid DESC LIMIT :n)",
        {"d": wer[0], "n": TICKETS_JE_DISCORD - 1},
    )
    ticket = secrets.token_urlsafe(32)
    db.execute(
        "INSERT INTO ticket (abdruck, bis, geraet, discord_id, discord_name, konto, sitzung)"
        " VALUES (?, ?, ?, ?, ?, ?, ?)",
        [abdruck(ticket), jetzt + (BESTAETIGUNG_GILT if sitzung else TICKET_GILT), geraet, *wer]
        + [konto, sitzung],
    )
    return ticket


def ticket_suchen(db, text, geraet, jetzt, mit_konto):
    zeile = db.execute(
        "SELECT * FROM ticket WHERE abdruck = ? AND bis > ? AND geraet = ?"
        " AND sitzung IS NULL AND (konto IS NOT NULL) = ?",
        [abdruck(text), jetzt, geraet, mit_konto],
    ).fetchone()
    return zeile or ablehnen("bad_ticket")


def bestaetigung_pruefen(v, db, konto):
    if v.anfrage.get("ticket") is None:
        raise Ablehnung("need_confirm")
    ticket = abdruck(feld(v.anfrage, "ticket"))
    gilt = db.execute(
        "SELECT 1 FROM ticket WHERE abdruck = ? AND bis > ? AND sitzung = ? AND konto = ? AND discord_id = ?",
        [ticket, v.jetzt, v.sitzung, konto["id"], konto["discord_id"]],
    ).fetchone()
    if not gilt:
        raise Ablehnung("bad_ticket")
    return ticket


def bestaetigung_einloesen(v, db, konto):
    """Gilt einmal. Scheitert der Vorgang danach noch, bleibt es gültig."""
    db.execute("DELETE FROM ticket WHERE abdruck = ?", [bestaetigung_pruefen(v, db, konto)])


def ablehnen(kennung):
    raise Ablehnung(kennung)


# --- Wege: anmelden ---


def info(v):
    with v.db(lesen=True) as db:
        werte = dict(db.execute("SELECT name, wert FROM einstellung").fetchall())
    return {
        "discord": v.dienst.discord.client_id(),
        "latest": werte.get("version_neueste"),
        "minimum": werte.get("version_mindestens"),
    }


def genau_eines(anfrage, a, b):
    """Welches der beiden Felder da ist; null zählt als nicht da."""
    da = [n for n in (a, b) if anfrage.get(n) is not None]
    if len(da) != 1:
        raise Ablehnung("bad_request")
    return da[0]


def registrieren(v):
    geraet = geraetename(v.anfrage)
    womit = genau_eines(v.anfrage, "code", "session")
    schutz = genau_eines(v.anfrage, "password", "ticket")
    name = name_lesen(v.anfrage)
    ausweis = feld(v.anfrage, womit)
    passwort = passwort_lesen(v.anfrage) if schutz == "password" else None

    def pruefen(db):
        """Zuerst die Einladung: Welche Namen es gibt, erfährt nur, wer eine hat."""
        if womit == "code":
            einladung = db.execute(
                "SELECT * FROM einladung WHERE code_abdruck = ?", [abdruck(code_lesen(ausweis))]
            ).fetchone()
        else:
            einladung = db.execute(
                "SELECT e.* FROM einladung e JOIN geraet g ON g.einladung = e.id"
                " WHERE g.sitzung_abdruck = ?",
                [abdruck(ausweis)],
            ).fetchone()
        if not einladung:
            raise Ablehnung("bad_code" if womit == "code" else "bad_session")
        einladung_pruefen(einladung, v.jetzt)
        if db.execute("SELECT 1 FROM konto WHERE einladung = ?", [einladung["id"]]).fetchone():
            raise Ablehnung("invite_used")
        if not name:
            raise Ablehnung("bad_name")
        if db.execute("SELECT 1 FROM konto WHERE name = ?", [name]).fetchone():
            raise Ablehnung("name_taken")
        ticket = None
        if passwort is None:
            ticket = ticket_suchen(db, feld(v.anfrage, "ticket"), geraet, v.jetzt, mit_konto=False)
            if discord_konto(db, ticket["discord_id"]):  # in der Zwischenzeit
                raise Ablehnung("bad_ticket")
        return einladung, ticket

    with v.versuch():
        with v.db(lesen=True) as db:
            pruefen(db)
        gespeichert = None
        if passwort is not None:
            passwort_pruefen(passwort, name)
            gespeichert = v.dienst.rechner.neu(passwort)
        code = neuer_code()
        with v.db() as db:
            einladung, ticket = pruefen(db)
            if womit == "session":
                db.execute("DELETE FROM geraet WHERE sitzung_abdruck = ?", [abdruck(ausweis)])
            nummer = db.execute(
                "INSERT INTO konto (einladung, name, passwort, wiederherstellung, discord_id,"
                " discord_name, ablage, erstellt) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                [einladung["id"], name, gespeichert, abdruck(code)]
                + ([ticket["discord_id"], ticket["discord_name"]] if ticket else [None, None])
                + [secrets.token_hex(16), v.jetzt],
            ).lastrowid
            if ticket:
                db.execute("DELETE FROM ticket WHERE discord_id = ?", [ticket["discord_id"]])
            return anmelden(db, konto_nummer(db, nummer), geraet, v.jetzt) | {"recovery": code}


def konto_nummer(db, nummer):
    return db.execute("SELECT * FROM konto WHERE id = ?", [nummer]).fetchone()


def konto_namens(db, name):
    return db.execute("SELECT * FROM konto WHERE name = ?", [name]).fetchone() if name else None


def discord_konto(db, discord_id):
    return db.execute("SELECT * FROM konto WHERE discord_id = ?", [discord_id]).fetchone()


def login(v):
    name, passwort, geraet = name_lesen(v.anfrage), passwort_lesen(v.anfrage), geraetename(v.anfrage)
    with v.db(lesen=True) as db:
        konto = konto_namens(db, name)
        # Fremde können ein Konto nur für Geräte bremsen, die es noch nicht kennt.
        bekannt = konto and db.execute(
            "SELECT 1 FROM geraet g JOIN kontositzung s USING (sitzung_abdruck) WHERE s.konto = ? AND g.name = ?",
            [konto["id"], geraet],
        ).fetchone()
    with v.versuch(f"{'gerät' if bekannt else 'login'}:{name}"):
        if not v.dienst.rechner.stimmt(passwort, konto and konto["passwort"]):
            raise Ablehnung("bad_login")
        with v.db() as db:
            jetzt = konto_nummer(db, konto["id"])
            if not jetzt or jetzt["passwort"] != konto["passwort"]:  # währenddessen geändert
                raise Ablehnung("bad_login")
            totp_pruefen(v, db, jetzt)
            return anmelden(db, jetzt, geraet, v.jetzt)


def konto_schliessen(db, konto):
    """Alles weg, womit bisher jemand hineinkam, außer Passwort und Wiederherstellungscode.

    Auch Geräte, die nur den Code hatten: Sonst könnten sie alle Plätze belegen und niemand käme hinein.
    """
    db.execute("DELETE FROM geraet WHERE einladung = ?", [konto["einladung"]])
    db.execute("DELETE FROM ticket WHERE konto = ?", [konto["id"]])
    db.execute(
        "UPDATE konto SET discord_id = NULL, discord_name = NULL, totp = NULL, totp_neu = NULL"
        " WHERE id = ?",
        [konto["id"]],
    )


def wiederherstellen(v):
    name, passwort, geraet = name_lesen(v.anfrage), passwort_lesen(v.anfrage), geraetename(v.anfrage)
    alt = abdruck(code_lesen(feld(v.anfrage, "recovery")))

    def pruefen(db):
        konto = konto_namens(db, name)
        if not konto or not hmac.compare_digest(konto["wiederherstellung"], alt):
            raise Ablehnung("bad_code")
        einladung_pruefen(einladung_von(db, konto), v.jetzt)
        return konto

    with v.versuch():
        with v.db(lesen=True) as db:
            pruefen(db)
        passwort_pruefen(passwort, name)
        gespeichert = v.dienst.rechner.neu(passwort)
        code = neuer_code()
        with v.db() as db:
            konto = pruefen(db)
            konto_schliessen(db, konto)
            db.execute(
                "UPDATE konto SET passwort = ?, wiederherstellung = ? WHERE id = ?",
                [gespeichert, abdruck(code), konto["id"]],
            )
            return anmelden(db, konto, geraet, v.jetzt) | {"recovery": code}


def discord_login(v):
    geraet = geraetename(v.anfrage)
    if v.anfrage.get("ticket") is not None:
        return discord_ticket(v, geraet)
    wer = v.discord_fragen()
    with v.versuch():
        ticket = None
        try:
            with v.db() as db:
                konto = discord_konto(db, wer[0])
                if konto:
                    totp_pruefen(v, db, konto)
                    return anmelden(db, konto, geraet, v.jetzt)
        except Ablehnung as a:
            if a.kennung not in ("totp_needed", "bad_totp"):
                raise
            # Der Discord-Code ist verbraucht, mit dem Ticket geht es ohne ihn weiter.
            with v.db() as db:
                ticket = ticket_neu(db, wer, geraet, v.jetzt, konto["id"])
            raise Ablehnung(a.kennung, ticket=ticket) from None
        with v.db() as db:
            return {"ticket": ticket_neu(db, wer, geraet, v.jetzt), "name": wer[1]}


def discord_ticket(v, geraet):
    text = feld(v.anfrage, "ticket")
    with v.versuch():
        try:
            with v.db() as db:
                ticket = ticket_suchen(db, text, geraet, v.jetzt, mit_konto=True)
                konto = konto_nummer(db, ticket["konto"])
                if konto["discord_id"] != ticket["discord_id"]:  # inzwischen gelöst
                    raise Ablehnung("bad_ticket")
                totp_pruefen(v, db, konto)
                db.execute("DELETE FROM ticket WHERE abdruck = ?", [abdruck(text)])
                return anmelden(db, konto, geraet, v.jetzt)
        except Ablehnung as a:
            if a.kennung == "bad_totp":
                with v.db() as db:
                    db.execute("UPDATE ticket SET fehler = fehler + 1 WHERE abdruck = ?", [abdruck(text)])
                    db.execute("DELETE FROM ticket WHERE fehler >= ?", [TICKET_VERSUCHE])
            raise


# --- Wege: mein Konto ---


def geraet_kennung(sitzung_abdruck):
    """Nennt ein Gerät, ohne dass man damit etwas anfangen könnte; wird nie neu vergeben."""
    return sitzung_abdruck[:8].hex()


def konto_zeigen(v):
    with v.db(lesen=True) as db:
        konto = v.konto(db)
        einladung = einladung_von(db, konto)
        geraete = db.execute(
            "SELECT * FROM geraet WHERE einladung = ? ORDER BY angemeldet, name", [einladung["id"]]
        ).fetchall()
    with v.sync(lesen=True) as db:
        benutzt = belegt(db, konto)
    return {
        "username": konto["name"],
        "discord": konto["discord_name"],
        "password": konto["passwort"] is not None,
        "totp": konto["totp"] is not None,
        "created": konto["erstellt"],
        "until": einladung["gueltig_bis"],
        "devices": [
            {
                "id": geraet_kennung(g["sitzung_abdruck"]),
                "name": g["name"],
                "since": g["angemeldet"],
                "seen": g["zuletzt"],
                "here": g["sitzung_abdruck"] == v.sitzung,
            }
            for g in geraete
        ],
        "max_devices": einladung["max_geraete"],
        "used": benutzt,
        "quota": v.dienst.kontingent,
    }


def andere_abmelden(v, db, konto):
    db.execute(
        "DELETE FROM geraet WHERE einladung = ? AND sitzung_abdruck != ?", [konto["einladung"], v.sitzung]
    )


def passwort_aendern(v):
    neu = passwort_lesen(v.anfrage, "new")
    konto = v.konto_lesen()
    passwort_pruefen(neu, konto["name"])

    def setzen(db, konto, gespeichert):
        db.execute("UPDATE konto SET passwort = ? WHERE id = ?", [gespeichert, konto["id"]])
        db.execute("DELETE FROM ticket WHERE konto = ?", [konto["id"]])
        andere_abmelden(v, db, konto)
        return {"ok": True}

    if konto["passwort"] is None:
        with v.db(lesen=True) as db:
            bestaetigung_pruefen(v, db, konto)
        gespeichert = v.dienst.rechner.neu(neu)
        with v.db() as db:
            konto = v.konto(db)
            if konto["passwort"] is not None:
                raise Ablehnung("bad_login")
            bestaetigung_einloesen(v, db, konto)
            return setzen(db, konto, gespeichert)
    if v.anfrage.get("old") is None:
        raise Ablehnung("bad_login")
    with v.nur_konto(konto["id"]):
        if not v.dienst.rechner.stimmt(passwort_lesen(v.anfrage, "old"), konto["passwort"]):
            raise Ablehnung("bad_login")
    gespeichert = v.dienst.rechner.neu(neu)
    with v.db() as db:
        jetzt = v.konto(db)
        if jetzt["passwort"] != konto["passwort"]:
            raise Ablehnung("bad_login")
        return setzen(db, jetzt, gespeichert)


def geraet_entfernen(v):
    alle = v.anfrage.get("all_others") is True
    welches = None if alle else feld(v.anfrage, "id")
    with v.db() as db:
        konto = v.konto(db)
        if alle:
            andere_abmelden(v, db, konto)
        for g in db.execute("SELECT * FROM geraet WHERE einladung = ?", [konto["einladung"]]).fetchall():
            if geraet_kennung(g["sitzung_abdruck"]) == welches:
                db.execute("DELETE FROM geraet WHERE sitzung_abdruck = ?", [g["sitzung_abdruck"]])
    return {"ok": True}


def discord_bestaetigen(v):
    """Ersetzt bei Konten ohne Passwort die Frage danach. Auch abgelaufen, denn löschen geht dann noch;
    alle anderen Wege prüfen den Ablauf selbst."""
    if v.konto_lesen(auch_abgelaufen=True)["discord_id"] is None:
        raise Ablehnung("discord_failed")
    wer = v.discord_fragen()
    with v.db() as db:
        konto = v.konto(db, auch_abgelaufen=True)
        if konto["discord_id"] != wer[0]:
            raise Ablehnung("discord_failed")
        return {"ticket": ticket_neu(db, wer, "", v.jetzt, konto["id"], v.sitzung)}


def discord_verbinden(v):
    konto = v.konto_lesen()
    if konto["passwort"] is not None and v.anfrage.get("password") is None:
        raise Ablehnung("need_password")

    def setzen(db, konto, wer):
        schon = discord_konto(db, wer[0])
        if schon and schon["id"] != konto["id"]:  # gehört schon zu einem anderen Konto
            raise Ablehnung("discord_failed")
        if konto["passwort"] is None and konto["discord_id"] != wer[0]:
            raise Ablehnung("need_password")  # sonst genügte eine offene App, um es zu übernehmen
        db.execute(
            "UPDATE konto SET discord_id = ?, discord_name = ? WHERE id = ?", [*wer, konto["id"]]
        )
        return {"discord": wer[1]}

    if konto["passwort"] is None:
        wer = v.discord_fragen()
        with v.db() as db:
            return setzen(db, v.konto(db), wer)
    with bestaetigt(v):  # erst das Passwort, der Code von Discord gilt nur einmal
        pass
    wer = v.discord_fragen()
    with v.db() as db:
        jetzt = v.konto(db)
        if jetzt["passwort"] != konto["passwort"]:
            raise Ablehnung("bad_login")
        return setzen(db, jetzt, wer)


def discord_loesen(v):
    if v.konto_lesen()["passwort"] is None or v.anfrage.get("password") is None:
        raise Ablehnung("need_password")
    with bestaetigt(v) as (db, konto):
        db.execute("UPDATE konto SET discord_id = NULL, discord_name = NULL WHERE id = ?", [konto["id"]])
        db.execute("DELETE FROM ticket WHERE konto = ?", [konto["id"]])
        return {"ok": True}


def totp_start(v):
    with bestaetigt(v) as (db, konto):
        geheimnis = secrets.token_bytes(20)
        db.execute(
            "UPDATE konto SET totp_neu = ?, totp_neu_bis = ? WHERE id = ?",
            [verbergen(v, geheimnis), v.jetzt + TOTP_ZEIGEN, konto["id"]],
        )
    text = base64.b32encode(geheimnis).decode()
    uri = f"otpauth://totp/Orange:{quote(konto['name'])}?secret={text}&issuer=Orange"
    return {"secret": text, "uri": uri}


def totp_an(v):
    code = feld(v.anfrage, "totp")
    with v.db() as db:
        konto = v.konto(db)
        with v.nur_totp(konto["id"]):
            if konto["totp_neu"] is None or konto["totp_neu_bis"] <= v.jetzt:
                raise Ablehnung("bad_totp")
            schritt = totp_schritt(lesbar(v, konto["totp_neu"]), code, v.jetzt, 0)
            if schritt is None:
                raise Ablehnung("bad_totp")
        db.execute(
            "UPDATE konto SET totp = totp_neu, totp_neu = NULL, totp_schritt = ? WHERE id = ?",
            [schritt, konto["id"]],
        )
        db.execute("DELETE FROM ticket WHERE konto = ?", [konto["id"]])
    return {"ok": True}


def totp_aus(v):
    with bestaetigt(v) as (db, konto):
        db.execute("UPDATE konto SET totp = NULL, totp_neu = NULL WHERE id = ?", [konto["id"]])
        return {"ok": True}


def neuer_wiederherstellungscode(v):
    with bestaetigt(v) as (db, konto):
        code = neuer_code()
        db.execute("UPDATE konto SET wiederherstellung = ? WHERE id = ?", [abdruck(code), konto["id"]])
        return {"recovery": code}


def loeschen(v):
    """Geht auch noch, wenn die Einladung abgelaufen oder gesperrt ist."""
    with bestaetigt(v, auch_abgelaufen=True) as (db, konto):
        konto_entfernen(v.dienst.daten, db, konto, v.jetzt)
    try:
        daten_entfernen(v.dienst.daten, konto)
    except sqlite3.Error:
        v.protokoll("v2/delete: Daten folgen beim Aufräumen")
    return {"ok": True}


def konto_entfernen(daten, db, konto, jetzt):
    """Erst das Konto, danach `daten_entfernen`. Die Einladung wird wieder frei."""
    try:
        # Zuerst: Lieber beim nächsten Start noch einmal löschen als eines Tages wieder da sein.
        with (daten / "geloescht").open("a") as f:
            f.write(f"{konto['ablage']} {datetime.fromtimestamp(jetzt, UTC):%Y-%m-%d}\n")
    except OSError as e:
        raise RuntimeError from e  # OSError hieße: Verbindung weg
    db.execute(
        "DELETE FROM geraet WHERE sitzung_abdruck IN (SELECT sitzung_abdruck FROM kontositzung WHERE konto = ?)",
        [konto["id"]],
    )
    db.execute("DELETE FROM konto WHERE id = ?", [konto["id"]])


def daten_entfernen(daten, konto):
    with syncdatenbank(daten) as db:
        daten_loeschen(db, konto["ablage"])
        # Auch die Berichte aus der Zeit, als es nur die Einladung gab.
        db.execute("DELETE FROM sync.bericht WHERE einladung = ?", [konto["einladung"]])


def nachraeumen(daten, jetzt):
    """Beim Start, täglich und nach dem Zurückspielen: Was einmal gelöscht war, bleibt es.
    Daten ohne Konto, von denen niemand weiß, warum, verschwinden erst nach 30 Tagen."""
    datei = daten / "geloescht"
    zeilen = [z.split() for z in datei.read_text().splitlines()] if datei.exists() else []
    grenze = f"{datetime.fromtimestamp(jetzt, UTC) - timedelta(days=400):%Y-%m-%d}"
    frisch = [z for z in zeilen if len(z) == 2 and z[1] > grenze]
    if frisch != zeilen:
        sicher_schreiben(datei, "".join(f"{a} {t}\n" for a, t in frisch))
    weg = {ablage for ablage, _ in frisch}
    with datenbank(daten, lesen=True) as db:  # meistens gibt es nichts zu tun
        wieder_da = [z[0] for z in db.execute("SELECT ablage FROM konto") if z[0] in weg]
    if wieder_da:
        with datenbank(daten) as db:
            for ablage in wieder_da:
                db.execute(
                    "DELETE FROM geraet WHERE sitzung_abdruck IN (SELECT s.sitzung_abdruck FROM kontositzung s"
                    " JOIN konto k ON k.id = s.konto WHERE k.ablage = ?)",
                    [ablage],
                )
                db.execute("DELETE FROM konto WHERE ablage = ?", [ablage])
    with datenbank(daten, lesen=True, sync=True) as db:
        da = {z[0] for z in db.execute("SELECT ablage FROM konto")}
        liegt = db.execute(
            "SELECT ablage FROM sync.dokument UNION SELECT ablage FROM sync.geteilt UNION SELECT ablage"
            " FROM sync.stand UNION SELECT ablage FROM sync.bericht WHERE ablage IS NOT NULL"
        )
        ohne = {z[0] for z in liegt} - da
        bekannt = dict(db.execute("SELECT ablage, seit FROM sync.verwaist").fetchall())
    # Gelöschte sofort. Anderes nicht: Vielleicht fehlt die Anmeldung nur, weil eine alte Sicherung läuft.
    fort = {a for a in ohne if a in weg or bekannt.get(a, jetzt) <= jetzt - VERWAIST_BLEIBT}
    neu, wieder = ohne - fort - bekannt.keys(), bekannt.keys() - ohne
    if fort or neu or wieder:
        with syncdatenbank(daten) as db:
            for ablage in fort:
                daten_loeschen(db, ablage)
            db.executemany("INSERT OR IGNORE INTO sync.verwaist VALUES (?, ?)", [(a, jetzt) for a in neu])
            db.executemany("DELETE FROM sync.verwaist WHERE ablage = ?", [(a,) for a in wieder])


WEGE = {
    "info": info,
    "register": registrieren,
    "login": login,
    "recover": wiederherstellen,
    "discord/login": discord_login,
    "account": konto_zeigen,
    "password": passwort_aendern,
    "devices/remove": geraet_entfernen,
    "discord/confirm": discord_bestaetigen,
    "discord/link": discord_verbinden,
    "discord/unlink": discord_loesen,
    "totp/start": totp_start,
    "totp/on": totp_an,
    "totp/off": totp_aus,
    "recovery": neuer_wiederherstellungscode,
    "delete": loeschen,
}
