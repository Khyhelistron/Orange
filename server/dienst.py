"""Anmeldedienst für Orange über HTTPS. Hier: Einladungen, Tagescode, Bremsen und der Eingang.

Konten stehen in konten.py, Sync und Teilen in ablage.py, die Datenbank in grund.py.
Schnittstelle und Einrichtung stehen in README.md, verwaltet wird mit verwaltung.py.
"""

import argparse
import hmac
import json
import math
import os
import secrets
import signal
import socket
import socketserver
import sqlite3
import ssl
import sys
import threading
import time
import traceback
from collections import deque
from contextlib import contextmanager
from datetime import datetime, timedelta
from datetime import time as uhrzeit
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from zoneinfo import ZoneInfo

import ablage
import berichte
import konten
import modelle
import updates
from discord_tausch import API, Discord
from grund import (
    ZEICHEN,
    Ablehnung,
    abdruck,
    anlegen,
    code_lesen,
    datenbank,
    feld,
    geraetename,
    gleich,
    sicher_schreiben,
    syncdatenbank,
)
from konten import einladung_antwort, einladung_pruefen, geraet_anmelden

DATEN = Path("/var/lib/orange-anmeldung")
EINSTELLUNGEN = Path("/etc/orange-anmeldung")
WIEN = ZoneInfo("Europe/Vienna")

TAGESCODE_LAENGE = 12  # rund 55 Bit; an der Länge erkennt der Dienst die Art des Codes

MAX_KOERPER = 4096
MAX_ANFRAGE = 65536  # alles zusammen: Anfragezeile, Kopfzeilen, Körper
MAX_GROSS = 3 * 1024 * 1024  # Körper, wo ein Dokument oder ein Skin kommt, und erst mit geprüfter Sitzung
MAX_KLEIN = 1024 * 1024  # Antworten darüber brauchen einen der Plätze für Großes
GROSSE_PLAETZE = 4  # je Konto nur einer
WARTEZEIT = 10  # Sekunden ohne ein einziges Byte
MODELL_WARTEZEIT = 180  # große Antworten (Modelle) über eine langsame Leitung dürfen länger je Stück warten
GESAMTZEIT = 20  # Sekunden für eine ganze Verbindung
GROSSE_ZEIT = 120  # für Großes: 3 MB brauchen bei 1 Mbit/s schon 24
MAX_VERBINDUNGEN = 200  # dazu passt TasksMax in orange-anmeldung.service
MAX_JE_ADRESSE = 4  # vier Verbindungen je Adresse
MAX_JE_NETZ = 16  # und höchstens so viele je /24: 50 Adressen aus einem Netz belegen sonst alles
MAX_UNFERTIG = 100  # Verbindungen ohne vollständige Anfrage; mehr dürfen es nie zugleich sein
MAX_NEU = 300  # neue Verbindungen je Sekunde, insgesamt (Bremse gegen den TLS-Handshake-Sturm)
MAX_NEU_JE_ADRESSE = 300  # dasselbe je Adresse; die Adressbremse (400/Minute) greift vorher
MAX_MERKEN = 20_000  # Einträge je Bremse, danach fallen die ältesten heraus
MAX_ZEITEN = 200_000  # Zeitstempel je Bremse; daraus folgt, wie viele Adressen sie sich merkt
MAX_TAGESSITZUNGEN = 2000  # je Tag; eine Adresse allein schafft das mit der Bremse nicht
MAX_TAGES_JE_ADRESSE = 40  # Anmeldungen mit dem Tagescode je Adresse und Tag
MAX_TAGES_JE_NETZ = 200  # dasselbe je /24 (die Adressen eines Anschlusses teilen sich das)

STATUS = {
    "bad_request": 400,
    "bad_code": 403,
    "bad_session": 403,
    "expired": 403,
    "revoked": 403,
    "too_many_devices": 403,
    "daily_off": 403,
    "pro_needed": 403,
    "bad_login": 403,
    "totp_needed": 403,
    "bad_totp": 403,
    "bad_ticket": 403,
    "use_account": 403,
    "invite_used": 403,
    "need_password": 403,
    "need_confirm": 403,
    "discord_off": 403,
    "discord_failed": 403,
    "quota": 403,
    "bad_name": 400,
    "weak_password": 400,
    "not_found": 404,
    "name_taken": 409,
    "conflict": 409,
    "too_large": 413,
    "slow_down": 429,
    "server_error": 500,
}

uhr = time.time  # die Tests stellen hier die Zeit um
takt = time.monotonic  # für die Bremsen: läuft weiter, auch wenn jemand die Uhr stellt


def protokoll(text):
    print(text, flush=True)


# --- Zeit ---


def wiener_tag(jetzt):
    return datetime.fromtimestamp(jetzt, WIEN).date()


def ende_des_tages(tag):
    """Mitternacht in Wien am Ende von `tag`, auch an Tagen mit 23 oder 25 Stunden."""
    return int(datetime.combine(tag + timedelta(days=1), uhrzeit(), WIEN).timestamp())


# --- Codes ---


def tagescode(schluessel, tag):
    """Folgt aus Schlüssel und Datum, wird also nirgends gespeichert."""
    zahl = int.from_bytes(hmac.digest(schluessel, tag.isoformat().encode(), "sha256"))
    code = ""
    for _ in range(TAGESCODE_LAENGE):
        zahl, rest = divmod(zahl, len(ZEICHEN))
        code += ZEICHEN[rest]
    return code


def tagescode_an(db):
    return db.execute("SELECT wert FROM einstellung WHERE name = 'tagescode'").fetchone()[0] == "an"


# --- Was die App anfragen kann ---


def tagescode_antwort(tag, jetzt):
    return {"kind": "daily", "valid_until": ende_des_tages(tag), "server_time": jetzt}


def einloesen(db, schluessel, anfrage, jetzt, adresse=None):
    code = code_lesen(feld(anfrage, "code"))
    geraet = geraetename(anfrage)
    if len(code) == TAGESCODE_LAENGE:
        return tagescode_einloesen(db, schluessel, code, jetzt, adresse)
    return einladung_einloesen(db, code, geraet, jetzt)


def netz_der(adresse):
    """Das /24 einer Adresse als Schlüssel; sonst die Adresse selbst."""
    teile = adresse.split(".")
    if len(teile) == 4 and all(t.isdigit() and int(t) < 256 for t in teile):
        return ".".join(teile[:3])
    return adresse


def netz(adresse):
    """Das /24 einer IPv4-Adresse; sonst die Adresse selbst (der Dienst hört nur auf IPv4)."""
    teile = adresse.split(".")
    if len(teile) == 4 and all(t.isdigit() and int(t) < 256 for t in teile):
        return ".".join(teile[:3]) + ".0/24"
    return adresse


def einladung_einloesen(db, code, geraet, jetzt):
    # Gesucht wird der SHA-256, nicht der Code: Die Suchzeit verrät nichts über den Code.
    einladung = db.execute(
        "SELECT * FROM einladung WHERE code_abdruck = ?", [abdruck(code)]
    ).fetchone()
    if not einladung:
        raise Ablehnung("bad_code")
    einladung_pruefen(einladung, jetzt)
    if db.execute("SELECT 1 FROM konto WHERE einladung = ?", [einladung["id"]]).fetchone():
        raise Ablehnung("use_account")
    sitzung = geraet_anmelden(db, einladung, geraet, jetzt)
    return {"session": sitzung} | einladung_antwort(einladung, jetzt)


def tagescode_einloesen(db, schluessel, code, jetzt, adresse=None):
    if not tagescode_an(db):
        raise Ablehnung("daily_off")
    tag = wiener_tag(jetzt)
    if not gleich(code, tagescode(schluessel, tag)):
        von_gestern = gleich(code, tagescode(schluessel, tag - timedelta(days=1)))
        raise Ablehnung("expired" if von_gestern else "bad_code")
    heute = db.execute("SELECT count(*) FROM tagessitzung WHERE tag = ?", [str(tag)]).fetchone()[0]
    if heute >= MAX_TAGESSITZUNGEN:
        raise Ablehnung("too_many_devices")
    tag_text = str(tag)
    # Eine Adresse (und ihr /24) soll den Tagescode nicht für alle aufbrauchen. Gezählt wird
    # mit einem Abdruck, nicht mit der Adresse: Die steht nirgends in der Datenbank.
    begrenzt = []
    if adresse:
        begrenzt = [
            ("adresse", hmac.new(schluessel, b"adresse:" + adresse.encode("utf-8", "surrogatepass"), "sha256").hexdigest()[:32], MAX_TAGES_JE_ADRESSE),
            ("netz", hmac.new(schluessel, b"netz:" + netz(adresse).encode("utf-8", "surrogatepass"), "sha256").hexdigest()[:32], MAX_TAGES_JE_NETZ),
        ]
    for art, wert, hoechstens in begrenzt:
        zeile = db.execute(
            "SELECT anzahl FROM tagessitzung_schluessel WHERE art = ? AND schluessel = ? AND tag = ?",
            [art, wert, tag_text],
        ).fetchone()
        if zeile and zeile["anzahl"] >= hoechstens:
            raise Ablehnung("slow_down", max(1, ende_des_tages(tag) - int(jetzt)))
    # Eine Woche aufheben, damit die App „abgelaufen“ statt „unbekannt“ hört.
    db.execute("DELETE FROM tagessitzung WHERE tag < ?", [str(tag - timedelta(days=7))])
    db.execute("DELETE FROM tagessitzung_schluessel WHERE tag < ?", [str(tag - timedelta(days=7))])
    sitzung = secrets.token_urlsafe(32)
    db.execute("INSERT INTO tagessitzung VALUES (?, ?)", [abdruck(sitzung), tag_text])
    for art, wert, _ in begrenzt:
        db.execute(
            "INSERT INTO tagessitzung_schluessel VALUES (?, ?, ?, 1)"
            " ON CONFLICT (art, schluessel, tag) DO UPDATE SET anzahl = anzahl + 1",
            [art, wert, tag_text],
        )
    return {"session": sitzung} | tagescode_antwort(tag, jetzt)


def sitzung_aus(anfrage):
    sitzung = feld(anfrage, "session")
    if not sitzung.isascii():
        raise Ablehnung("bad_session")
    return abdruck(sitzung)


def erneuern(db, schluessel, anfrage, jetzt):
    sitzung = sitzung_aus(anfrage)
    einladung = db.execute(
        "SELECT e.*, s.konto FROM einladung e JOIN geraet g ON g.einladung = e.id"
        " LEFT JOIN kontositzung s USING (sitzung_abdruck) WHERE g.sitzung_abdruck = ?",
        [sitzung],
    ).fetchone()
    if einladung:
        einladung_pruefen(einladung, jetzt)
        try:
            db.execute("UPDATE geraet SET zuletzt = ? WHERE sitzung_abdruck = ?", [jetzt, sitzung])
            db.execute("COMMIT")  # schon hier, damit auch ein Fehler dabei gefangen wird
        except sqlite3.Error:
            # Platte voll: Wer angemeldet ist, bleibt es trotzdem.
            if db.in_transaction:
                db.execute("ROLLBACK")
            protokoll("renew: zuletzt nicht gespeichert")
        return einladung_antwort(einladung, jetzt, einladung["konto"] is not None)

    zeile = db.execute(
        "SELECT tag FROM tagessitzung WHERE sitzung_abdruck = ?", [sitzung]
    ).fetchone()
    if not zeile:
        raise Ablehnung("bad_session")
    tag = wiener_tag(jetzt)
    if zeile["tag"] != str(tag):
        raise Ablehnung("expired")
    if not tagescode_an(db):
        raise Ablehnung("daily_off")
    return tagescode_antwort(tag, jetzt)


def abmelden(db, schluessel, anfrage, jetzt):
    sitzung = sitzung_aus(anfrage)
    db.execute("DELETE FROM geraet WHERE sitzung_abdruck = ?", [sitzung])
    db.execute("DELETE FROM tagessitzung WHERE sitzung_abdruck = ?", [sitzung])
    return {"ok": True}


def gesundheit(db, schluessel, anfrage, jetzt):
    tagescode_an(db)  # scheitert, wenn die Datenbank nicht lesbar ist
    return {"ok": True}


WEGE = {
    ("POST", "/v1/redeem"): einloesen,
    ("POST", "/v1/renew"): erneuern,
    ("POST", "/v1/logout"): abmelden,
    ("GET", "/v1/health"): gesundheit,
} | {("POST", f"/v2/{weg}"): aktion for weg, aktion in (konten.WEGE | ablage.WEGE | berichte.WEGE | updates.WEGE | modelle.WEGE).items()}
V1 = {einloesen, erneuern, abmelden, gesundheit}
# Angemeldete dürfen öfter fragen: Der erste Abgleich holt oder schickt bis zu 200 Dokumente.
OFT = set(ablage.WEGE.values()) | {konten.konto_zeigen}
FALSCH = {"bad_code", "bad_login", "bad_totp", "bad_ticket"}  # zählt als Fehlversuch


class Vorgang:
    """Eine Anfrage an /v2 mit allem, was die Regeln in konten.py und ablage.py brauchen."""

    def __init__(self, dienst, adresse, verbindung, anfrage, sitzung=None):
        self.dienst = dienst
        self.adresse = adresse
        self.verbindung = verbindung
        self.anfrage = anfrage
        self.jetzt = int(uhr())
        self._sitzung = sitzung
        self.am_ende = []  # wird aufgerufen, wenn die Antwort verschickt ist

    def db(self, **wie):
        return datenbank(self.dienst.daten, **wie)

    def sync(self, **wie):
        """Nie öffnen, während `db` offen ist: Sonst wartet die Anmeldung auf den Sync."""
        return syncdatenbank(self.dienst.daten, **wie)

    def protokoll(self, text):
        protokoll(text)

    @property
    def sitzung(self):
        if self._sitzung is None:
            self._sitzung = sitzung_aus(self.anfrage)
        return self._sitzung

    def konto(self, db, auch_abgelaufen=False):
        return konten.konto_der_sitzung(db, self.sitzung, self.jetzt, auch_abgelaufen)

    def konto_lesen(self, auch_abgelaufen=False):
        with self.db(lesen=True) as db:
            return self.konto(db, auch_abgelaufen)

    @contextmanager
    def versuch(self, wer=None):
        """Eine Anmeldung. Zählt vorher als Fehlversuch und nimmt ihn zurück, wenn es keiner war:
        So kommen auch gleichzeitige Versuche nicht an der Bremse vorbei."""
        self.dienst.einloesungen.pruefen(self.adresse)
        with self.gebremst(self.dienst.fehlversuche, self.adresse):
            if wer:
                with self.gebremst(self.dienst.raten, wer):
                    yield
            else:
                yield
        self.dienst.einloesungen.zaehlen(self.adresse)

    @contextmanager
    def gebremst(self, bremse, wer):
        bremse.nehmen(wer)
        try:
            yield
        except Ablehnung as a:
            if a.kennung not in FALSCH:
                bremse.zurueckgeben(wer)
            raise
        except BaseException:
            bremse.zurueckgeben(wer)
            raise
        bremse.zurueckgeben(wer)

    def nur_konto(self, nummer):
        """Passwort in einer bestehenden Sitzung: eigener Zähler, den Fremde nicht füllen können."""
        return self.gebremst(self.dienst.raten_sitzung, nummer)

    def nur_totp(self, nummer):
        return self.gebremst(self.dienst.raten_totp, nummer)

    def discord_fragen(self):
        self.dienst.discordfragen.nehmen(self.adresse)
        self.dienst.verlaengern(self.verbindung, GROSSE_ZEIT)
        return self.dienst.discord.wer(self.anfrage)

    def grosser_platz(self, konto):
        """Höchstens vier große Anfragen zugleich, je Konto eine, bis die Antwort weg ist."""
        dienst = self.dienst
        with dienst.sperre:
            if konto in dienst.grosse or len(dienst.grosse) >= GROSSE_PLAETZE:
                raise Ablehnung("slow_down", 2)
            dienst.grosse.add(konto)

        def freigeben():
            with dienst.sperre:
                dienst.grosse.discard(konto)

        self.am_ende.append(freigeben)
        dienst.verlaengern(self.verbindung, GROSSE_ZEIT)


# --- HTTPS ---


class Bremse:
    """Erlaubt je Adresse `anzahl` Ereignisse in `fenster` Sekunden.

    Steht im Arbeitsspeicher. Welche Adressen gerade gesperrt sind, merkt sich der Dienst
    gehasht in `bremsen.json` (siehe Dienst.bremsen_sichern), damit ein Neustart die Sperre
    nicht aufhebt; die Adresse selbst steht dort nicht.
    """

    def __init__(self, anzahl, fenster):
        self.anzahl = anzahl
        self.fenster = fenster
        self.zeiten = {}
        # Jeder Eintrag hält bis zu `anzahl` Zeitstempel; so bleibt der Speicher begrenzt.
        self.merken = min(MAX_MERKEN, max(100, MAX_ZEITEN // max(1, anzahl)))
        self.gesperrt = {}  # Hash -> bis wann (Uhr), für Adressen, die gerade warten müssen
        self.hasher = None  # setzt der Dienst: Adresse -> Hash
        self.sperre = threading.Lock()

    def warten(self, zeiten):
        return zeiten[0] + self.fenster - takt() if len(zeiten) == self.anzahl else 0

    def _gesperrt(self, adresse):
        if not self.hasher:
            return 0
        return self.gesperrt.get(self.hasher(adresse), 0) - uhr()

    def sperren(self, adresse, bis):
        """Merkt die Adresse bis `bis` (Uhr) vor, auch über einen Neustart hinweg."""
        if not self.hasher:
            return
        with self.sperre:
            if len(self.gesperrt) > 5000:
                jetzt = uhr()
                self.gesperrt = {h: b for h, b in self.gesperrt.items() if b > jetzt}
            self.gesperrt[self.hasher(adresse)] = bis

    def pruefen(self, adresse, zaehlen=False):
        with self.sperre:
            rest = self._gesperrt(adresse)
            if rest > 0:
                raise Ablehnung("slow_down", math.ceil(rest))
            warten = math.ceil(self.warten(self.zeiten.get(adresse, ())))
            if warten > 0:
                if self.hasher:
                    # Aufheben, was jetzt zu viel war, überlebt so einen Neustart.
                    self.gesperrt[self.hasher(adresse)] = uhr() + warten
                raise Ablehnung("slow_down", warten)
            if zaehlen:
                self.eintragen(adresse)

    def nehmen(self, adresse):
        """Prüfen und zählen in einem, damit gleichzeitige Versuche nicht alle durchkommen."""
        self.pruefen(adresse, zaehlen=True)

    def zaehlen(self, adresse):
        with self.sperre:
            self.eintragen(adresse)

    def eintragen(self, adresse):
        self.zeiten.setdefault(adresse, deque(maxlen=self.anzahl)).append(takt())
        if len(self.zeiten) > self.merken:
            del self.zeiten[next(iter(self.zeiten))]

    def zurueckgeben(self, adresse):
        with self.sperre:
            if zeiten := self.zeiten.get(adresse):
                zeiten.pop()
            if not zeiten:
                self.zeiten.pop(adresse, None)

    def aufraeumen(self):
        with self.sperre:
            grenze = takt() - self.fenster
            self.zeiten = {a: z for a, z in self.zeiten.items() if z[-1] > grenze}
            jetzt = uhr()
            self.gesperrt = {h: b for h, b in self.gesperrt.items() if b > jetzt}


class Verzoegerung(Bremse):
    """Sperrt nie ganz: Nach `frei` Ereignissen wächst der Abstand zum nächsten bis `hoechstens`."""

    def __init__(self, frei, hoechstens, fenster):
        super().__init__(frei + 10, fenster)
        self.frei = frei
        self.hoechstens = hoechstens

    def warten(self, zeiten):
        zuviel = sum(z > takt() - self.fenster for z in zeiten) - self.frei
        return zeiten[-1] + min(2**zuviel, self.hoechstens) - takt() if zuviel >= 0 else 0


class Begrenzt:
    """Liest höchstens `rest` Bytes, danach sieht es aus wie das Ende der Verbindung."""

    def __init__(self, quelle, rest):
        self.quelle = quelle
        self.rest = rest

    def readline(self, n):
        return self.abziehen(self.quelle.readline(min(n, self.rest)))

    def read(self, n):
        return self.abziehen(self.quelle.read(min(n, self.rest)))

    def abziehen(self, stueck):
        self.rest -= len(stueck)
        return stueck

    def close(self):
        self.quelle.close()


class Anfrage(BaseHTTPRequestHandler):
    timeout = WARTEZEIT

    def setup(self):
        super().setup()
        self.rfile = Begrenzt(self.rfile, MAX_ANFRAGE)

    def do_GET(self):
        self.bearbeiten()

    def do_POST(self):
        self.bearbeiten()

    def bearbeiten(self):
        aktion = WEGE.get((self.command, self.path))
        self.vorgang = Vorgang(self.server, self.client_address[0], self.connection, {})
        self.vorgang.kopfzeile = self.headers.get("Authorization", "")
        try:
            self.beantworten(aktion)
        finally:
            for tun in self.vorgang.am_ende:
                tun()

    def beantworten(self, aktion):
        try:
            antwort = self.ausfuehren(aktion)
            status, warten, ergebnis = 200, 0, "ok"
        except Ablehnung as a:
            antwort, status = {"error": a.kennung} | a.mehr, STATUS[a.kennung]
            warten, ergebnis = a.warten, a.kennung
            if a.kennung == "slow_down":
                self.server.bremsen_sichern()  # damit ein Neustart die Sperre nicht aufhebt
        except OSError:
            raise  # Verbindung weg oder zu langsam: niemand mehr da, der eine Antwort liest
        except Exception as e:
            antwort, status, warten, ergebnis = {"error": "server_error"}, 500, 0, fehlerstelle(e)
        if aktion is not gesundheit or status != 200:
            # Nie den angefragten Pfad selbst: Darin könnte ein Code stehen.
            protokoll(f"{self.path.removeprefix('/v1/').lstrip('/') if aktion else 'unbekannt'}: {ergebnis}")
        self.senden(status, antwort, warten)

    def ausfuehren(self, aktion):
        server, adresse = self.server, self.client_address[0]
        (server.viele_anfragen if aktion in OFT else server.anfragen).nehmen(adresse)
        if not aktion:
            raise Ablehnung("not_found")
        if aktion in ablage.GROSS:
            self.gross_lesen()
            return aktion(self.vorgang)
        if aktion not in V1:
            self.vorgang.anfrage = self.lesen(berichte.MAX_KOERPER if aktion is berichte.melden else MAX_KOERPER)
            return aktion(self.vorgang)
        anfrage = self.lesen() if self.command == "POST" else {}
        if aktion is einloesen:
            server.fehlversuche.pruefen(adresse)
            server.einloesungen.pruefen(adresse)
        try:
            with datenbank(server.daten) as db:
                if aktion is einloesen:
                    antwort = einloesen(db, server.tagesschluessel, anfrage, int(uhr()), adresse)
                else:
                    antwort = aktion(db, server.tagesschluessel, anfrage, int(uhr()))
            if aktion is einloesen:
                server.einloesungen.zaehlen(adresse)
            return antwort
        except Ablehnung as a:
            if a.kennung == "bad_code":
                server.fehlversuche.zaehlen(adresse)
            raise

    def laenge(self):
        laenge = self.headers.get("Content-Length", "")
        if not (laenge.isascii() and laenge.isdigit() and len(laenge) < 10):
            raise Ablehnung("bad_request")
        return int(laenge)

    def lesen(self, hoechstens=MAX_KOERPER):
        laenge = self.laenge()
        self.rfile.rest = max(self.rfile.rest, 2 * hoechstens)
        # Auch Zuviel erst abnehmen: Sonst geht die Antwort beim Schließen verloren.
        koerper = self.rfile.read(laenge)
        if laenge > hoechstens:
            raise Ablehnung("too_large")
        try:
            anfrage = json.loads(koerper)
        except (ValueError, RecursionError):
            raise Ablehnung("bad_request") from None
        if len(koerper) != laenge or not isinstance(anfrage, dict):
            raise Ablehnung("bad_request")
        return anfrage

    def gross_lesen(self):
        """Erst die Sitzung aus der Kopfzeile, dann ein Platz, dann erst der Körper."""
        laenge = self.laenge()
        self.rfile.rest = MAX_GROSS
        try:
            if laenge > MAX_GROSS:
                raise Ablehnung("too_large")
            art, _, sitzung = self.headers.get("Authorization", "").partition(" ")
            if art.lower() != "bearer":
                raise Ablehnung("bad_session")
            vorgang = self.vorgang = Vorgang(
                self.server,
                self.client_address[0],
                self.connection,
                {},
                sitzung_aus({"session": sitzung.strip()}),
            )
            vorgang.grosser_platz(vorgang.konto_lesen()["id"])
        except Ablehnung:
            # Abnehmen, ohne es aufzuheben, sonst geht die Antwort beim Schließen verloren.
            while laenge > 0 and (stueck := self.rfile.read(min(laenge, 65536))):
                laenge -= len(stueck)
            raise
        koerper = self.rfile.read(laenge)
        if len(koerper) != laenge:
            raise Ablehnung("bad_request")
        with self.server.zerlegen:
            ablage.zerlegen(vorgang, koerper)

    def senden(self, status, antwort, warten=0):
        self.server.fertig(self.connection)  # die Anfrage ist gelesen, sie belegt keinen Platz mehr
        stuecke = antwort if isinstance(antwort, list) else [json.dumps(antwort).encode()]
        self.request_version = "HTTP/1.0"  # bei einer Anfrage ohne Version fehlten sonst die Kopfzeilen
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(sum(map(len, stuecke))))
        self.send_header("Cache-Control", "no-store")
        if warten:
            self.send_header("Retry-After", str(warten))
        self.end_headers()
        gross = sum(map(len, stuecke)) > MAX_KLEIN  # ein Modell: darf länger als WARTEZEIT unterwegs sein
        if gross:
            self.connection.settimeout(MODELL_WARTEZEIT)
        try:
            for stueck in stuecke:
                daten = stueck.lesen() if isinstance(stueck, ablage.Spaeter) else stueck
                blick = memoryview(daten)
                for i in range(0, len(blick), 262144):  # in Stücken: so gilt der Timeout je Stück, nicht für die ganze Antwort
                    self.wfile.write(blick[i:i + 262144])
        finally:
            if gross:
                self.connection.settimeout(WARTEZEIT)

    def send_error(self, code, message=None, explain=None):
        """Damit antwortet http.server selbst, wenn es eine Anfrage nicht versteht."""
        self.close_connection = True
        self.senden(400, {"error": "bad_request"})

    def version_string(self):
        return "Orange"

    def log_message(self, *_):
        pass


def fehlerstelle(fehler):
    """Art und Ort ohne den Text der Meldung, der Angaben des Nutzers enthalten könnte."""
    ort = traceback.extract_tb(fehler.__traceback__)[-1]
    return f"{type(fehler).__name__} in {ort.name}, Zeile {ort.lineno}"


class Dienst(ThreadingHTTPServer):
    request_queue_size = 64

    def __init__(self, adresse, port, daten, zertifikat, schluessel, discord=None):
        self.daten = daten
        self.tagesschluessel = anlegen(daten)
        try:
            konten.nachraeumen(daten, int(uhr()))
            berichte.nachraeumen(daten, int(uhr()))
        except (sqlite3.Error, OSError) as e:  # Platte voll: Anmelden soll trotzdem gehen
            protokoll(f"Aufräumen: {fehlerstelle(e)}")
        self.discord = discord or Discord(EINSTELLUNGEN / "discord.json")
        self.rechner = konten.Rechner()
        self.kontingent = ablage.KONTINGENT
        self.max_klein = MAX_KLEIN
        # Je Adresse:
        self.verbindungen = Bremse(400, 60)  # auch solche, aus denen nie eine Anfrage wird
        self.fehlversuche = Bremse(10, 15 * 60)  # falsche Codes und Passwörter
        self.einloesungen = Bremse(20, 15 * 60)  # gelungene Anmeldungen
        self.anfragen = Bremse(60, 60)  # alles außer:
        self.viele_anfragen = Bremse(300, 60)  # Sync, Teilen, Konto ansehen
        self.discordfragen = Bremse(20, 15 * 60)
        # Je Konto:
        # Erst nach so vielen, wie eine einzelne Adresse nie schafft: Sonst könnte jeder, der den Namen
        # kennt, dem Besitzer mit einem neuen PC beim Anmelden im Weg stehen.
        self.raten = Verzoegerung(300, 30, 60 * 60)
        self.raten_sitzung = Verzoegerung(10, 30, 15 * 60)
        self.raten_totp = Verzoegerung(5, 300, 60 * 60)
        self.geholt = Bremse(30, 15 * 60)  # geteilte Skins
        self.grosse = set()  # Konten mit einer großen Anfrage
        self.downloads = Bremse(10, 60 * 60)  # Updates, je Gerät
        self.modelle = Bremse(10, 60 * 60)  # Modell-Downloads, je Konto (ein Modell wiegt bis 95 MB)
        self.laden = set()  # Geräte, die gerade eines laden
        self.zerlegen = threading.Lock()
        self.offen = {}  # Verbindung -> (Adresse, spätestes Ende)
        self.unfertig = {}  # Verbindung -> (Adresse, angekommen); einfügungsgeordnet
        self.neu = deque()  # Zeitpunkte der neuen Verbindungen der letzten Sekunde
        self.neu_adresse = {}  # Adresse -> dasselbe
        self.sperre = threading.Lock()
        self.aufgeraeumt = time.monotonic()
        self._gesichert = 0.0
        self._bremsen_stand = None
        for bremse in vars(self).values():
            if type(bremse) is Bremse:
                bremse.hasher = self._hash
        self.bremsen_laden()
        tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        tls.minimum_version = ssl.TLSVersion.TLSv1_2
        tls.load_cert_chain(zertifikat, schluessel)
        super().__init__((adresse, port), Anfrage)
        # Handshake erst im eigenen Thread, sonst hält ein langsames Gegenüber alle anderen auf.
        self.socket = tls.wrap_socket(self.socket, server_side=True, do_handshake_on_connect=False)

    def server_bind(self):
        # Ohne die Namensauflösung, die HTTPServer hier macht.
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address

    def process_request(self, request, client_address):
        adresse = client_address[0]
        jetzt = time.monotonic()
        zu_viel = frei = False
        with self.sperre:
            # Neue Verbindungen je Sekunde begrenzen: Der TLS-Handshake kostet mehr Rechenzeit,
            # als ein einzelner Rechner mit 780 Verbindungen je Sekunde schafft.
            while self.neu and jetzt - self.neu[0] > 1.0:
                self.neu.popleft()
            von_hier_neu = self.neu_adresse.setdefault(adresse, deque())
            while von_hier_neu and jetzt - von_hier_neu[0] > 1.0:
                von_hier_neu.popleft()
            netz = netz_der(adresse)
            von_netz = sum(netz_der(a) == netz for a, _ in self.offen.values())
            if len(self.neu) >= MAX_NEU or len(von_hier_neu) >= MAX_NEU_JE_ADRESSE:
                zu_viel = True
            else:
                self.neu.append(jetzt)
                von_hier_neu.append(jetzt)
                von_hier = sum(a == adresse for a, _ in self.offen.values())
                frei = (
                    len(self.offen) < MAX_VERBINDUNGEN
                    and von_hier < MAX_JE_ADRESSE
                    and von_netz < MAX_JE_NETZ
                )
                if frei:
                    # Zu viele Verbindungen ohne vollständige Anfrage: die älteste weicht.
                    # So kann niemand mit stummen Verbindungen alle Plätze belegen.
                    while len(self.unfertig) >= MAX_UNFERTIG:
                        alt = next(iter(self.unfertig))
                        self.unfertig.pop(alt, None)
                        self.offen.pop(alt, None)
                        try:
                            socket.socket.shutdown(alt, socket.SHUT_RDWR)
                        except OSError:
                            pass
                    self.offen[request] = (adresse, jetzt + GESAMTZEIT)
                    self.unfertig[request] = (adresse, jetzt)
        if zu_viel:
            self.shutdown_request(request)
        elif frei:
            try:
                self.verbindungen.nehmen(adresse)
            except Ablehnung:
                return self.shutdown_request(request)
            super().process_request(request, client_address)
        else:
            self.shutdown_request(request)

    def fertig(self, verbindung):
        """Die Anfrage ist gelesen: Die Verbindung belegt keinen Platz für Unfertiges mehr."""
        with self.sperre:
            self.unfertig.pop(verbindung, None)

    def close_request(self, request):
        with self.sperre:
            self.offen.pop(request, None)
            self.unfertig.pop(request, None)
        super().close_request(request)

    def verlaengern(self, verbindung, sekunden):
        with self.sperre:
            if verbindung in self.offen:
                self.offen[verbindung] = (self.offen[verbindung][0], time.monotonic() + sekunden)

    def service_actions(self):
        """Ruft serve_forever mindestens zweimal je Sekunde auf."""
        jetzt = time.monotonic()
        with self.sperre:
            zu_lang = [v for v, (_, ende) in self.offen.items() if jetzt > ende]
        for verbindung in zu_lang:
            try:
                # Am TLS vorbei, das gerade der andere Thread benutzt; der wacht davon auf.
                socket.socket.shutdown(verbindung, socket.SHUT_RDWR)
            except OSError:
                pass
        if jetzt - self.aufgeraeumt > 60:
            self.aufgeraeumt = jetzt
            for bremse in vars(self).values():
                if isinstance(bremse, Bremse):
                    bremse.aufraeumen()
            with self.sperre:
                for a in [a for a, d in self.neu_adresse.items() if not d or jetzt - d[-1] > 1.0]:
                    self.neu_adresse.pop(a, None)
            self.bremsen_sichern(0)

    def handle_error(self, request, client_address):
        fehler = sys.exception()
        if not isinstance(fehler, OSError):  # abgebrochene Verbindungen sind keine Meldung wert
            protokoll(f"Verbindung: {fehlerstelle(fehler)}")

    def _hash(self, wer):
        """Der Schlüssel für `bremsen.json`: mit dem Tagesschlüssel gehasht, nicht lesbar.
        `wer` ist eine Adresse oder eine Kontonummer (bei `raten` und `raten_sitzung`)."""
        if not isinstance(wer, bytes):
            wer = str(wer).encode("utf-8", "surrogatepass")
        return hmac.new(self.tagesschluessel, wer, "sha256").hexdigest()[:32]

    def bremsen_laden(self):
        """Gesperrte Adressen aus `bremsen.json` zurückholen; sie gelten nach einem Neustart weiter."""
        try:
            stand = json.loads((self.daten / "bremsen.json").read_text("utf-8"))
        except (OSError, ValueError):
            return
        if not isinstance(stand, dict):
            return
        jetzt = uhr()
        for name, eintraege in stand.items():
            bremse = getattr(self, name, None)
            if type(bremse) is not Bremse or not isinstance(eintraege, dict):
                continue
            for h, bis in eintraege.items():
                if isinstance(h, str) and isinstance(bis, (int, float)) and bis > jetzt:
                    bremse.gesperrt[h] = bis

    def bremsen_sichern(self, hoechstens_alle=5.0):
        """Schreibt die gerade gesperrten Adressen (gehasht) mit ihrer Restzeit auf die Platte."""
        jetzt = time.monotonic()
        if hoechstens_alle and jetzt - self._gesichert < hoechstens_alle:
            return
        self._gesichert = jetzt
        wand = uhr()
        stand = {}
        for name, bremse in vars(self).items():
            if type(bremse) is Bremse:
                werte = {h: b for h, b in bremse.gesperrt.items() if b > wand}
                if werte:
                    stand[name] = werte
        text = json.dumps(stand, sort_keys=True)
        if text == self._bremsen_stand:
            return
        self._bremsen_stand = text
        try:
            sicher_schreiben(self.daten / "bremsen.json", text)
        except OSError:
            pass  # Platte voll: der Dienst läuft weiter, nur das Merken fällt aus


def main(argv=None):
    os.umask(0o077)
    p = argparse.ArgumentParser(description="Anmeldedienst für Orange")
    p.add_argument("--adresse", default="0.0.0.0")
    p.add_argument("--port", type=int, default=8443)
    p.add_argument("--daten", type=Path, default=DATEN)
    p.add_argument("--zertifikat", type=Path, default=EINSTELLUNGEN / "zertifikat.pem")
    p.add_argument("--schluessel", type=Path, default=EINSTELLUNGEN / "schluessel.pem")
    p.add_argument("--discord", type=Path, default=EINSTELLUNGEN / "discord.json")
    p.add_argument("--discord-api", default=API, help="nur für Tests")
    args = p.parse_args(argv)
    try:
        discord = Discord(args.discord, args.discord_api)
    except ValueError as e:
        p.error(f"--discord-api: {e}")
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    with Dienst(args.adresse, args.port, args.daten, args.zertifikat, args.schluessel, discord) as dienst:
        protokoll(f"Orange-Anmeldung läuft auf Port {dienst.server_port}")
        dienst.serve_forever()


if __name__ == "__main__":
    main()
