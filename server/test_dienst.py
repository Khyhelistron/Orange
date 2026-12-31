"""Tests gegen den laufenden Dienst auf 127.0.0.1:  python -m unittest test_dienst

Der Dienst läuft im selben Prozess, damit die Tests seine Uhr stellen können.
Gebraucht wird `openssl` für ein Wegwerf-Zertifikat.
"""

import contextlib
import io
import json
import signal
import socket
import sqlite3
import ssl
import sys
import tempfile
import threading
import time
import unittest
from datetime import datetime, timedelta
from http.client import HTTPSConnection
from pathlib import Path

import dienst
import verwaltung
import zertifikat
from dienst import WIEN

STUNDE = 3600
TAG = 86400


def wien(text):
    return datetime.fromisoformat(text).replace(tzinfo=WIEN).timestamp()


class Pruefung(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        ordner = tempfile.TemporaryDirectory()
        cls.addClassCleanup(ordner.cleanup)
        cls.zertifikat = Path(ordner.name, "zertifikat.pem")
        cls.schluessel = Path(ordner.name, "schluessel.pem")
        zertifikat.erzeugen(ordner.name)  # wie in einrichten.sh
        cls.tls = ssl.create_default_context(cafile=cls.zertifikat)
        cls.tls.check_hostname = False

    def setUp(self):
        ordner = tempfile.TemporaryDirectory()
        self.addCleanup(ordner.cleanup)
        self.daten = Path(ordner.name)
        self.addCleanup(setattr, sys, "stdin", sys.stdin)
        sys.stdin = io.StringIO()  # nie rückfragen, egal von wo die Tests gestartet sind
        self.uhr_stellen("2027-01-15 12:00")
        self.addCleanup(setattr, dienst, "uhr", time.time)
        self.addCleanup(setattr, dienst, "takt", time.monotonic)
        self.zeilen = []
        self.addCleanup(setattr, dienst, "protokoll", dienst.protokoll)
        dienst.protokoll = self.zeilen.append
        self.starten()
        self.addCleanup(self.beenden)

    def starten(self):
        self.dienst = dienst.Dienst("127.0.0.1", 0, self.daten, self.zertifikat, self.schluessel)
        self.lauf = threading.Thread(target=self.dienst.serve_forever, args=[0.05])
        self.lauf.start()

    def beenden(self):
        self.dienst.shutdown()
        self.lauf.join()
        self.dienst.server_close()

    def uhr_stellen(self, text):
        self.jetzt = wien(text)
        dienst.uhr = dienst.takt = lambda: self.jetzt

    def bremse_loesen(self):
        self.dienst.anfragen.zeiten.clear()
        self.dienst.fehlversuche.zeiten.clear()
        self.dienst.einloesungen.zeiten.clear()

    # Als App

    def senden(self, weg, koerper=None, methode="POST", kopf={}):
        verbindung = HTTPSConnection(
            "127.0.0.1", self.dienst.server_port, timeout=10, context=self.tls
        )
        with contextlib.closing(verbindung):
            verbindung.request(methode, weg, koerper, kopf)
            antwort = verbindung.getresponse()
            self.kopf = antwort.headers
            return antwort.status, json.loads(antwort.read())

    def app(self, weg, **felder):
        return self.senden(f"/v1/{weg}", json.dumps(felder))

    def einloesen(self, code, geraet="PC"):
        status, antwort = self.app("redeem", code=code, device=geraet)
        self.assertEqual(status, 200, antwort)
        return antwort

    def abgelehnt(self, kennung, weg, **felder):
        status, antwort = self.app(weg, **felder)
        self.assertEqual(antwort, {"error": kennung})
        self.assertEqual(status, dienst.STATUS[kennung])

    def roh(self, daten):
        """Schickt Bytes durch TLS und liefert alles, was zurückkommt."""
        with socket.create_connection(("127.0.0.1", self.dienst.server_port), 10) as s:
            with self.tls.wrap_socket(s) as t:
                t.sendall(daten)
                return b"".join(iter(lambda: t.recv(4096), b""))

    # Als Besitzer

    def admin(self, *worte):
        aus = io.StringIO()
        with contextlib.redirect_stdout(aus):
            verwaltung.main(["--daten", str(self.daten), *worte])
        return aus.getvalue()

    def admin_fehler(self, *worte):
        fehler = io.StringIO()
        with contextlib.redirect_stderr(fehler), self.assertRaises(SystemExit) as e:
            self.admin(*worte)
        self.assertNotIn(e.exception.code, (0, None))
        return fehler.getvalue() if e.exception.code == 2 else e.exception.code

    def einladen(self, name="Max", *mehr):
        if not mehr:
            mehr = ["--tage", "30"]
        return self.code_aus(self.admin("einladung", "neu", name, *mehr))

    def tagescode(self):
        return self.code_aus(self.admin("tagescode"))

    @staticmethod
    def code_aus(text):
        return next(z.strip() for z in text.splitlines() if z.startswith("    "))


class Einladungen(Pruefung):
    def test_einloesen_und_erneuern(self):
        code = self.einladen()
        self.assertRegex(code, f"^([{dienst.ZEICHEN}]{{4}}-){{3}}[{dienst.ZEICHEN}]{{4}}$")
        antwort = self.einloesen(code)
        sitzung = antwort.pop("session")
        self.assertEqual(len(sitzung), 43)
        erwartet = {
            "kind": "invite",
            "valid_until": int(self.jetzt) + 3 * TAG,
            "server_time": int(self.jetzt),
        }
        self.assertEqual(antwort, erwartet)

        self.jetzt += 6 * STUNDE
        status, antwort = self.app("renew", session=sitzung)
        self.assertEqual(status, 200)
        self.assertEqual(antwort["valid_until"], int(self.jetzt) + 3 * TAG)
        self.assertIn("15.01.2027 12:00  15.01.2027 18:00", self.admin("geraete", "liste", "Max"))

    def test_schreibweise_des_codes(self):
        code = self.einladen()
        self.einloesen(f"  {code.lower().replace('-', ' ')}\n")
        self.einloesen(code.replace("-", ""))

    def test_falscher_code(self):
        self.einladen()
        for code in ("", "AAAA-AAAA-AAAA-AAAA", "AAAA-AAAA-AAAA", "ÄÖ€\ud800", "x" * 3000):
            self.abgelehnt("bad_code", "redeem", code=code, device="PC")

    def test_drittes_geraet(self):
        code = self.einladen()
        erstes = self.einloesen(code, "PC")["session"]
        self.einloesen(code, "Laptop")
        self.abgelehnt("too_many_devices", "redeem", code=code, device="Drittes")
        self.assertEqual(self.app("logout", session=erstes), (200, {"ok": True}))
        self.abgelehnt("bad_session", "renew", session=erstes)
        self.assertEqual(self.app("logout", session=erstes), (200, {"ok": True}))
        self.einloesen(code, "Drittes")

    def test_anzahl_der_geraete_einstellbar(self):
        code = self.einladen("Max", "--tage", "30", "--geraete", "1")
        self.einloesen(code, "PC")
        self.abgelehnt("too_many_devices", "redeem", code=code, device="Laptop")

    def test_gleicher_name_ersetzt_die_alte_sitzung(self):
        code = self.einladen()
        alt = self.einloesen(code, "PC")["session"]
        neu = self.einloesen(code, " PC ")["session"]
        self.abgelehnt("bad_session", "renew", session=alt)
        self.assertEqual(self.app("renew", session=neu)[0], 200)
        self.assertIn("1 von 2", self.admin("einladung", "liste"))

    def test_ablauf_und_verlaengern(self):
        code = self.einladen("Max", "--bis", "16.01.2027")
        ende = int(wien("2027-01-17 00:00"))
        antwort = self.einloesen(code)
        self.assertEqual(antwort["valid_until"], ende)  # nicht länger als die Einladung
        sitzung = antwort["session"]
        self.jetzt = ende - 1
        self.assertEqual(self.app("renew", session=sitzung)[0], 200)
        self.jetzt = ende
        self.abgelehnt("expired", "renew", session=sitzung)
        self.abgelehnt("expired", "redeem", code=code, device="PC")
        self.assertIn("abgelaufen", self.admin("einladung", "liste"))

        self.admin("einladung", "verlaengern", "max", "--tage", "10")
        self.assertEqual(self.app("renew", session=sitzung)[0], 200)
        self.assertIn("27.01.2027", self.admin("einladung", "liste"))
        self.assertIn("schon bis", self.admin_fehler("einladung", "verlaengern", "Max", "--tage", "5"))

    def test_sperren(self):
        code = self.einladen()
        sitzung = self.einloesen(code)["session"]
        self.admin("einladung", "sperren", "Max")
        self.abgelehnt("revoked", "renew", session=sitzung)
        self.abgelehnt("revoked", "redeem", code=code, device="Laptop")
        self.admin("einladung", "sperren", "Max", "--aufheben")
        self.assertEqual(self.app("renew", session=sitzung)[0], 200)

    def test_geraet_abmelden(self):
        code = self.einladen()
        pc = self.einloesen(code, "PC")["session"]
        laptop = self.einloesen(code, "Laptop")["session"]
        self.assertIn("kein Gerät", self.admin_fehler("geraete", "abmelden", "Max", "Handy"))
        self.admin("geraete", "abmelden", "Max", "PC")
        self.abgelehnt("bad_session", "renew", session=pc)
        self.assertEqual(self.app("renew", session=laptop)[0], 200)
        self.assertIn("1 Gerät ", self.admin("geraete", "abmelden", "Max", "--alle"))
        self.abgelehnt("bad_session", "renew", session=laptop)

    def test_gleichzeitig_einloesen(self):
        code = self.einladen()
        zugleich = dienst.MAX_JE_ADRESSE  # mehr nimmt der Dienst von hier nicht an
        start = threading.Barrier(zugleich)
        ergebnisse = []

        def einer(nummer):
            start.wait()
            ergebnisse.append(self.app("redeem", code=code, device=f"PC {nummer}"))

        faeden = [threading.Thread(target=einer, args=[n]) for n in range(zugleich)]
        for f in faeden:
            f.start()
        for f in faeden:
            f.join()
        self.assertEqual(sorted(s for s, _ in ergebnisse), [200] * 2 + [403] * (zugleich - 2))
        self.assertIn("2 von 2", self.admin("einladung", "liste"))


class Tagescode(Pruefung):
    def test_gilt_bis_mitternacht(self):
        self.uhr_stellen("2027-01-15 23:59:59")
        code = self.tagescode()
        self.assertRegex(code, r"^\w{4}-\w{4}-\w{4}$")
        antwort = self.einloesen(code)
        self.assertEqual(antwort["kind"], "daily")
        self.assertEqual(antwort["valid_until"], int(self.jetzt) + 1)
        self.assertEqual(self.app("renew", session=antwort["session"])[0], 200)

        self.jetzt += 1
        self.abgelehnt("expired", "renew", session=antwort["session"])
        self.abgelehnt("expired", "redeem", code=code, device="PC")
        self.assertNotEqual(self.tagescode(), code)
        self.einloesen(self.tagescode())
        self.jetzt += TAG
        self.abgelehnt("bad_code", "redeem", code=code, device="PC")

    def tag_pruefen(self, tag, stunden):
        """Derselbe Code vom ersten bis zum letzten Moment des Tages, davor und danach ein anderer."""
        beginn = int(wien(f"{tag} 00:00"))
        self.jetzt = beginn
        code = self.tagescode()
        antwort = self.einloesen(code)
        self.assertEqual(antwort["valid_until"] - beginn, stunden * STUNDE)
        self.jetzt = beginn - 1
        self.assertNotEqual(self.tagescode(), code)
        self.jetzt = beginn + stunden * STUNDE - 1
        self.assertEqual(self.tagescode(), code)
        self.assertEqual(self.app("renew", session=antwort["session"])[0], 200)
        self.jetzt += 1
        self.assertNotEqual(self.tagescode(), code)
        self.abgelehnt("expired", "renew", session=antwort["session"])

    def test_gewoehnlicher_tag(self):
        self.tag_pruefen("2027-01-15", 24)

    def test_beginn_der_sommerzeit(self):
        self.tag_pruefen("2027-03-28", 23)

    def test_ende_der_sommerzeit(self):
        self.tag_pruefen("2027-10-31", 25)

    def test_jahreswechsel(self):
        self.tag_pruefen("2027-12-31", 24)

    def test_abschalten(self):
        code = self.tagescode()
        sitzung = self.einloesen(code)["session"]
        self.assertIn("abgeschaltet", self.admin("tagescode", "aus"))
        self.abgelehnt("daily_off", "redeem", code=code, device="PC")
        self.abgelehnt("daily_off", "renew", session=sitzung)
        self.assertIn(code, self.admin("tagescode", "an"))
        self.assertEqual(self.app("renew", session=sitzung)[0], 200)

    def test_alte_sitzungen_verschwinden(self):
        for _ in range(10):
            self.einloesen(self.tagescode())
            self.jetzt += TAG
        with dienst.datenbank(self.daten) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM tagessitzung").fetchone()[0], 8)


class Bremsen(Pruefung):
    def test_fehlversuche(self):
        code = self.einladen()
        sitzung = self.einloesen(code)["session"]
        for _ in range(10):
            self.abgelehnt("bad_code", "redeem", code="AAAA-AAAA-AAAA-AAAA", device="PC")
        self.abgelehnt("slow_down", "redeem", code=code, device="PC")
        self.assertEqual(self.kopf["Retry-After"], "900")
        self.assertEqual(self.app("renew", session=sitzung)[0], 200)  # Angemeldete merken nichts
        self.jetzt += 15 * 60
        self.einloesen(code)

    def test_viele_anmeldungen(self):
        sitzung = self.einloesen(self.tagescode())["session"]
        for _ in range(19):
            self.einloesen(self.tagescode())
        self.abgelehnt("slow_down", "redeem", code=self.tagescode(), device="PC")
        self.assertEqual(self.kopf["Retry-After"], str(15 * 60))
        self.assertEqual(self.app("renew", session=sitzung)[0], 200)
        self.jetzt += 15 * 60
        self.einloesen(self.tagescode())

    def test_hoechstzahl_der_tagessitzungen(self):
        self.addCleanup(setattr, dienst, "MAX_TAGESSITZUNGEN", dienst.MAX_TAGESSITZUNGEN)
        dienst.MAX_TAGESSITZUNGEN = 3
        sitzungen = [self.einloesen(self.tagescode())["session"] for _ in range(3)]
        self.abgelehnt("too_many_devices", "redeem", code=self.tagescode(), device="PC")
        self.assertEqual(self.app("renew", session=sitzungen[0])[0], 200)
        self.einloesen(self.einladen("Max", "--tage", "3"))  # Einladungen zählen nicht mit
        self.app("logout", session=sitzungen[0])
        self.einloesen(self.tagescode())
        self.jetzt += TAG
        self.einloesen(self.tagescode())

    def test_eine_adresse_belegt_nicht_alles(self):
        # Eine Adresse allein darf nur einen kleinen Teil der Plätze und der Tagessitzungen bekommen.
        self.assertLessEqual(dienst.MAX_JE_ADRESSE * 50, dienst.MAX_VERBINDUNGEN)
        bremse = self.dienst.einloesungen
        self.assertLess(bremse.anzahl * TAG / bremse.fenster, dienst.MAX_TAGESSITZUNGEN)
        # Jede Verbindung ist ein Faden, systemd muss so viele zulassen.
        unit = Path(dienst.__file__).with_name("orange-anmeldung.service").read_text(encoding="utf-8")
        self.assertGreater(int(unit.split("TasksMax=")[1].split()[0]), dienst.MAX_VERBINDUNGEN)

    def test_viele_anfragen(self):
        for _ in range(60):
            self.assertEqual(self.senden("/v1/health", methode="GET")[0], 200)
        self.assertEqual(self.senden("/v1/health", methode="GET"), (429, {"error": "slow_down"}))
        self.jetzt += 60
        self.assertEqual(self.senden("/v1/health", methode="GET")[0], 200)

    def test_adressen_werden_vergessen(self):
        self.abgelehnt("bad_code", "redeem", code="A", device="PC")
        self.jetzt += 15 * 60
        self.dienst.aufgeraeumt -= 61
        time.sleep(0.3)
        self.assertEqual((self.dienst.anfragen.zeiten, self.dienst.fehlversuche.zeiten), ({}, {}))


class Schutz(Pruefung):
    def test_stumme_verbindungen_verdraengen(self):
        """Wer viele Verbindungen aufmacht und nichts schickt, nimmt niemandem den Platz weg.

        Die stummen kommen von anderen Adressen (127.0.0.2, .3, ...), damit die eigene
        Adressbremse nicht schon nach vier Verbindungen dichtmacht.
        """
        self.addCleanup(setattr, dienst, "GESAMTZEIT", dienst.GESAMTZEIT)
        dienst.GESAMTZEIT = 60
        stumm = []
        for i in range(dienst.MAX_UNFERTIG + 5):
            s = socket.socket()
            s.settimeout(10)
            # je /24 nur MAX_JE_NETZ Adressen, sonst macht die Netzbremse dicht
            s.bind((f"127.{1 + i // 250}.{i % 250}.2", 0))
            s.connect(("127.0.0.1", self.dienst.server_port))
            stumm.append(s)
        self.addCleanup(lambda: [s.close() for s in stumm])
        time.sleep(0.5)
        self.assertLessEqual(len(self.dienst.unfertig), dienst.MAX_UNFERTIG)
        self.assertEqual(self.senden("/v1/health", methode="GET")[0], 200)

    def test_gesperrte_adresse_bleibt_nach_neustart_gesperrt(self):
        code = self.einladen()
        for _ in range(10):
            self.abgelehnt("bad_code", "redeem", code="AAAA-AAAA-AAAA-AAAA", device="PC")
        self.abgelehnt("slow_down", "redeem", code=code, device="PC")
        self.beenden()
        self.starten()
        self.abgelehnt("slow_down", "redeem", code=code, device="PC")
        # Die Datei nennt die Adresse nicht, nur ihren Abdruck.
        self.assertNotIn(b"127.0.0.1", (self.daten / "bremsen.json").read_bytes())

    def test_tagescode_je_adresse_begrenzt(self):
        self.addCleanup(setattr, dienst, "MAX_TAGES_JE_ADRESSE", dienst.MAX_TAGES_JE_ADRESSE)
        dienst.MAX_TAGES_JE_ADRESSE = 3
        for _ in range(3):
            self.einloesen(self.tagescode())
        self.abgelehnt("slow_down", "redeem", code=self.tagescode(), device="PC")
        self.jetzt += TAG
        self.einloesen(self.tagescode())


class KaputteAnfragen(Pruefung):
    def tearDown(self):
        self.bremse_loesen()
        self.assertEqual(self.senden("/v1/health", methode="GET"), (200, {"ok": True}))
        self.assertFalse([z for z in self.zeilen if "Zeile" in z], "Fehler im Dienst")

    def test_koerper(self):
        for koerper in (b"", b"{", b"[]", b"null", b'"x"', b"\xff\xfe", b"[" * 4000, b"{}", b"9" * 4096):
            self.assertEqual(self.senden("/v1/redeem", koerper), (400, {"error": "bad_request"}), koerper)

    def test_felder(self):
        for felder in (
            {"code": "A"},
            {"device": "PC"},
            {"code": 1, "device": "PC"},
            {"code": None, "device": "PC"},
            {"code": "A", "device": ["PC"]},
            {"code": "A", "device": " "},
            {"code": "A", "device": "x" * 41},
            {"code": "A", "device": "a\x1b[2Jb"},
            {"code": "A", "device": "a\ud800"},
        ):
            self.abgelehnt("bad_request", "redeem", **felder)
        self.abgelehnt("bad_request", "renew")
        self.abgelehnt("bad_request", "logout", session=5)
        for sitzung in ("", "x", "ä", "\ud800", "'; DROP TABLE geraet; --"):
            self.abgelehnt("bad_session", "renew", session=sitzung)

    def test_zu_gross(self):
        for groesse in (4097, 60_000):
            self.assertEqual(self.senden("/v1/redeem", b" " * groesse), (413, {"error": "too_large"}))
        kopf = b"POST /v1/redeem HTTP/1.1\r\nContent-Length: 999999999\r\n\r\n"
        self.assertIn(b"too_large", self.roh(kopf + b"x" * dienst.MAX_ANFRAGE))

    def test_laenge(self):
        for laenge in (b"-1", b"abc", b"+5", b"1_0", b"9" * 5000, "٣".encode()):
            antwort = self.roh(b"POST /v1/renew HTTP/1.1\r\nContent-Length: " + laenge + b"\r\n\r\n{}")
            self.assertTrue(antwort.startswith(b"HTTP/1.0 400 "), laenge)
        stueckweise = b"POST /v1/renew HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n"
        self.assertIn(b"bad_request", self.roh(stueckweise))

    def test_kein_http(self):
        for daten in (
            b"Unsinn\r\n\r\n",
            b"\x00\xff\r\n\r\n",
            b"DELETE /v1/redeem HTTP/1.1\r\n\r\n",
            b"GET /v1/health HTTP/9.9\r\n\r\n",
            b"GET /v1/health HTTP/1.1\r\n" + b"X: y\r\n" * 200 + b"\r\n",
        ):
            antwort = self.roh(daten)
            self.assertTrue(antwort.startswith(b"HTTP/1.0 400 "), antwort[:80])
            self.assertTrue(antwort.endswith(b'{"error": "bad_request"}'), antwort[-80:])
        antwort = self.roh(b"GET /" + b"a" * dienst.MAX_ANFRAGE)
        self.assertTrue(antwort.startswith(b"HTTP/1.0 404 "), antwort[:80])

    def test_unbekannte_wege(self):
        nicht_gefunden = (404, {"error": "not_found"})
        self.assertEqual(self.senden("/", methode="GET"), nicht_gefunden)
        self.assertEqual(self.senden("/v1/redeem", methode="GET"), nicht_gefunden)
        self.assertEqual(self.senden("/v1/health", "{}"), nicht_gefunden)
        self.assertEqual(self.senden("/v1/redeem?code=GEHEIM", "{}"), nicht_gefunden)
        self.assertNotIn("GEHEIM", " ".join(self.zeilen))

    def test_ohne_tls(self):
        with socket.create_connection(("127.0.0.1", self.dienst.server_port), 10) as s:
            s.sendall(b"GET /v1/health HTTP/1.1\r\n\r\n")
            with contextlib.suppress(ConnectionError):
                self.assertNotIn(b"200", s.recv(4096))

    def test_langsame_verbindungen(self):
        self.addCleanup(setattr, dienst, "GESAMTZEIT", dienst.GESAMTZEIT)
        dienst.GESAMTZEIT = 1
        adresse = ("127.0.0.1", self.dienst.server_port)
        stumm = [socket.create_connection(adresse, 10) for _ in range(dienst.MAX_JE_ADRESSE - 1)]
        beginn = time.monotonic()
        self.assertEqual(self.senden("/v1/health", methode="GET")[0], 200)  # hält niemanden auf
        self.assertLess(time.monotonic() - beginn, 0.9)
        # Tröpfelt ständig ein Byte und käme so um die Wartezeit je Byte herum.
        with socket.create_connection(adresse, 10) as s, self.tls.wrap_socket(s) as t:
            with self.assertRaises(OSError):
                for _ in range(100):
                    t.sendall(b"G")
                    time.sleep(0.05)
        for s in stumm:
            with s, contextlib.suppress(ConnectionError):
                self.assertEqual(s.recv(1), b"")
        time.sleep(0.2)
        self.assertEqual(self.dienst.offen, {})

    def test_zu_viele_verbindungen(self):
        adresse = ("127.0.0.1", self.dienst.server_port)
        stumm = [socket.create_connection(adresse, 10) for _ in range(dienst.MAX_JE_ADRESSE)]
        time.sleep(0.3)
        with self.assertRaises(OSError):
            self.senden("/v1/health", methode="GET")
        for s in stumm:
            s.close()
        time.sleep(0.3)


class Betrieb(Pruefung):
    def test_neustart(self):
        code = self.einladen()
        sitzung = self.einloesen(code)["session"]
        heute = self.tagescode()
        gast = self.einloesen(heute)["session"]
        self.beenden()
        self.starten()
        self.assertEqual(self.app("renew", session=sitzung)[0], 200)
        self.assertEqual(self.app("renew", session=gast)[0], 200)
        self.assertEqual(self.tagescode(), heute)
        self.einloesen(code, "Laptop")
        self.abgelehnt("too_many_devices", "redeem", code=code, device="Drittes")

    def test_nichts_geheimes_gespeichert(self):
        code = self.einladen()
        heute = self.tagescode()
        geheim = [code, heute, self.einloesen(code)["session"], self.einloesen(heute)["session"]]
        self.abgelehnt("bad_code", "redeem", code="FALS-CHER-CODE-XXXX", device="PC")
        self.admin("sichern")
        alles = " ".join(self.zeilen).encode()
        for datei in self.daten.rglob("*"):
            if datei.is_file():
                alles += datei.read_bytes()
        for wert in [*geheim, "FALS-CHER-CODE-XXXX", "127.0.0.1"]:
            self.assertNotIn(wert.encode(), alles)
            self.assertNotIn(wert.replace("-", "").encode(), alles)

    def test_sicherung(self):
        code = self.einladen()
        sitzung = self.einloesen(code)["session"]
        for _ in range(16):
            self.admin("sichern")
            self.jetzt += TAG
        ordner = self.daten / "sicherung"
        namen = sorted(d.name for d in ordner.iterdir())
        self.assertEqual(len(namen), 14 + 2)
        self.assertEqual(namen[13:], [f"{n}-2027-01-{t}.db" for n, t in (("anmeldung", 30), ("sync", 29), ("sync", 30))])

        self.beenden()
        (self.daten / "anmeldung.db").write_bytes((ordner / namen[13]).read_bytes())
        self.starten()
        self.assertEqual(self.app("renew", session=sitzung)[0], 200)

    def test_verwaltung(self):
        self.assertIn("Noch keine", self.admin("einladung", "liste"))
        self.einladen("Änne Ü", "--bis", "2027-12-31", "--geraete", "1")
        self.assertIn("gibt es schon", self.admin_fehler("einladung", "neu", "Änne Ü", "--tage", "3"))
        self.assertIn("Keine Einladung", self.admin_fehler("einladung", "sperren", "Moritz"))
        self.assertIn("vorbei", self.admin_fehler("einladung", "neu", "A", "--bis", "14.01.2027"))
        self.assertIn("zehn Jahre", self.admin_fehler("einladung", "neu", "A", "--bis", "9999-12-31"))
        self.assertIn("kein Datum", self.admin_fehler("einladung", "neu", "A", "--bis", "31.02.2027"))
        self.assertIn("Zahl von", self.admin_fehler("einladung", "neu", "A", "--tage", "-1"))
        self.admin_fehler("einladung", "neu", "A")
        self.admin_fehler("geraete", "abmelden", "Änne Ü")
        self.assertIn("kein Gerät angemeldet", self.admin("geraete", "liste", "Änne Ü"))
        self.assertIn("31.12.2027  0 von 1", self.admin("einladung", "liste"))
        self.einloesen(self.tagescode())
        uebersicht = self.admin("uebersicht")
        self.assertIn("1 gültig, 0 abgelaufen, 0 gesperrt", uebersicht)
        self.assertIn("an, heute 1", uebersicht)
        self.assertIn("noch keine", uebersicht)

    def test_appdatei(self):
        datei = json.loads(
            self.admin("appdatei", "192.0.2.7", "--port", "9443", "--zertifikat", str(self.zertifikat))
        )
        self.assertEqual(datei["host"], "192.0.2.7")
        self.assertEqual(datei["port"], 9443)
        self.assertEqual(datei["name"], "orange-anmeldung")
        # Genau damit lässt sich der Dienst prüfen.
        tls = ssl.create_default_context(cadata=datei["cert"])
        with socket.create_connection(("127.0.0.1", self.dienst.server_port), 10) as offen:
            tls.wrap_socket(offen, server_hostname=datei["name"]).close()
        ohne_port = self.admin_fehler("appdatei", "x", "--zertifikat", str(self.zertifikat))
        self.assertIn("--port", ohne_port)
        # Der geheime Schlüssel darf nie in die App.
        self.assertIn("kein lesbares", self.admin_fehler("appdatei", "x", "--port", "1", "--zertifikat", str(self.schluessel)))

    def test_datenbank_kaputt(self):
        self.beenden()
        with contextlib.closing(sqlite3.connect(self.daten / "anmeldung.db")) as db:
            db.execute("DROP TABLE geraet")
        # Ohne anlegen(), das die Tabelle wieder erzeugen würde.
        ganz, dienst.anlegen = dienst.anlegen, lambda daten: b"x" * 32
        try:
            self.starten()
        finally:
            dienst.anlegen = ganz
        self.abgelehnt("server_error", "renew", session="x")
        self.assertRegex(self.zeilen[-1], r"^renew: OperationalError in erneuern, Zeile \d+$")

    def test_programmstart_und_sigterm(self):
        self.beenden()
        port = self.dienst.server_port
        ergebnis = []

        def von_aussen():
            for _ in range(50):
                with contextlib.suppress(OSError):
                    ergebnis.append(self.senden("/v1/health", methode="GET"))
                    break
                time.sleep(0.1)
            signal.raise_signal(signal.SIGTERM)

        faden = threading.Thread(target=von_aussen)
        alt = signal.getsignal(signal.SIGTERM)
        self.addCleanup(signal.signal, signal.SIGTERM, alt)
        faden.start()
        with self.assertRaises(SystemExit) as e:
            dienst.main(
                ["--adresse", "127.0.0.1", "--port", str(port), "--daten", str(self.daten)]
                + ["--zertifikat", str(self.zertifikat), "--schluessel", str(self.schluessel)]
            )
        faden.join()
        self.assertEqual(e.exception.code, 0)
        self.assertEqual(ergebnis, [(200, {"ok": True})])
        self.assertEqual(self.zeilen[-1], f"Orange-Anmeldung läuft auf Port {port}")
        self.starten()


if __name__ == "__main__":
    unittest.main()
