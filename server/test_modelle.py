"""Tests für modelle.py gegen den laufenden Dienst:  python -m unittest test_modelle"""

import contextlib
import json
from http.client import HTTPSConnection

import dienst
from test_konten import Kontopruefung, TAG


class Modelle(Kontopruefung):
    def hinlegen(self, name="hog26", inhalt=b"MODELL" * 10_000, pro=None, konten=None):
        ordner = self.daten / "modelle"
        ordner.mkdir(exist_ok=True)
        (ordner / f"{name}.pt").write_bytes(inhalt)
        if pro is not None:
            (ordner / "konfig.json").write_text(json.dumps({name: {"pro": pro}}), "utf-8")
        if konten is not None:
            (ordner / "pro.json").write_text(json.dumps(konten), "utf-8")
        return inhalt

    def holen(self, name, sitzung):
        v = HTTPSConnection("127.0.0.1", self.dienst.server_port, timeout=10, context=self.tls)
        with contextlib.closing(v):
            feld = {"name": name}
            if sitzung is not None:
                feld["session"] = sitzung
            koerper = json.dumps(feld).encode()
            v.request("POST", "/v2/modell/holen", koerper, {"Content-Length": str(len(koerper))})
            a = v.getresponse()
            return a.status, a.read()

    def test_ein_gueltiges_konto_bekommt_das_modell(self):
        inhalt = self.hinlegen()
        sitzung = self.konto()["session"]
        self.assertEqual(self.holen("hog26", sitzung), (200, inhalt))
        self.assertEqual(self.ok("modell/liste", session=sitzung), {"models": ["hog26"]})

    def test_ohne_sitzung_nichts(self):
        self.hinlegen()
        status, _ = self.holen("hog26", None)
        self.assertIn(status, (400, 403))  # ohne Sitzung kommt niemand an das Modell

    def test_falsche_sitzung_nichts(self):
        self.hinlegen()
        status, roh = self.holen("hog26", "x" * 43)
        self.assertEqual(json.loads(roh)["error"], "bad_session")

    def test_unbekanntes_modell(self):
        sitzung = self.konto()["session"]
        status, roh = self.holen("gibtsnicht", sitzung)
        self.assertEqual(json.loads(roh)["error"], "not_found")

    def test_kein_ausbruch_aus_dem_ordner(self):
        self.hinlegen()
        sitzung = self.konto()["session"]
        for name in ("../anmeldung", "..\\x", "a/b", "hog26.pt"):
            status, roh = self.holen(name, sitzung)
            self.assertEqual(json.loads(roh)["error"], "bad_request", name)

    def test_pro_modell_nur_mit_pro(self):
        inhalt = self.hinlegen(pro=True, konten=[])
        sitzung = self.konto()["session"]
        status, roh = self.holen("hog26", sitzung)
        self.assertEqual(json.loads(roh)["error"], "pro_needed")
        # Konto in die Pro-Liste nehmen: dann bekommt es das Modell.
        (self.daten / "modelle" / "pro.json").write_text(json.dumps(["max"]), "utf-8")
        self.assertEqual(self.holen("hog26", sitzung), (200, inhalt))

    def test_abgelaufenes_konto_nichts(self):
        self.hinlegen()
        sitzung = self.konto()["session"]
        self.jetzt += 40 * TAG  # die Einladung dieses Kontos ist nun abgelaufen
        status, roh = self.holen("hog26", sitzung)
        self.assertEqual(json.loads(roh)["error"], "expired")

    def test_ein_platz_je_konto(self):
        """Ein großes Modell belegt einen Platz; ein zweiter Download desselben Kontos wartet."""
        self.hinlegen(name="gross", inhalt=b"M" * (3 * 1024 * 1024))
        sitzung = self.konto()["session"]
        import socket, threading, time
        self.addCleanup(setattr, dienst, "MAX_KLEIN", dienst.MAX_KLEIN)
        dienst.MAX_KLEIN = 1024 * 1024

        def anfangen():
            s = socket.create_connection(("127.0.0.1", self.dienst.server_port), 5)
            w = self.tls.wrap_socket(s)
            koerper = json.dumps({"name": "gross", "session": sitzung}).encode()
            w.sendall(
                b"POST /v2/modell/holen HTTP/1.1\r\nHost: x\r\nContent-Length: %d\r\n\r\n" % len(koerper)
                + koerper
            )
            return w

        erste = anfangen()
        self.addCleanup(erste.close)
        time.sleep(0.3)
        zweite = anfangen()
        self.addCleanup(zweite.close)
        zweite.settimeout(5)
        self.assertIn(b"429", zweite.recv(200))

    def test_kontingent_je_konto(self):
        """10 Modelle in der Stunde je Konto, danach slow_down."""
        self.hinlegen()
        sitzung = self.konto()["session"]
        for _ in range(10):
            self.assertEqual(self.holen("hog26", sitzung)[0], 200)
        self.assertEqual(self.holen("hog26", sitzung)[0], 429)
        self.jetzt += 60 * 60
        self.assertEqual(self.holen("hog26", sitzung)[0], 200)

    def test_grosse_datei_kommt_vollstaendig(self):
        """Ein 5-MB-Modell wird in Stücken geschickt und kommt vollständig an."""
        inhalt = self.hinlegen(name="gross", inhalt=b"M" * (5 * 1024 * 1024))
        sitzung = self.konto()["session"]
        status, roh = self.holen("gross", sitzung)
        self.assertEqual(status, 200)
        self.assertEqual(len(roh), len(inhalt))
        self.assertEqual(roh[:16], inhalt[:16])
