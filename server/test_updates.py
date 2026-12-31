"""Tests für updates.py gegen den laufenden Dienst:  python -m unittest test_updates"""

import base64
import contextlib
import hashlib
import io
import json
import sys
import tracemalloc
import unittest
from http.client import HTTPSConnection
from types import SimpleNamespace
from unittest import mock

import dienst
import updates
from test_konten import Kontopruefung

UNTERSCHRIFT = base64.b64encode(b"u" * 64).decode()  # der Dienst kann sie nicht prüfen, das tut die App


def update(version="1.1.0", programm=b"MZ" + b"neu" * 50_000, art="weitergabe", sperrt="-", **falsch):
    f = {"groesse": len(programm), "summe": hashlib.sha256(programm).hexdigest()} | falsch
    text = (
        f"{updates.ANFANG}\nVersion: {version}\nGroesse: {f['groesse']}\nSHA-256: {f['summe']}\n"
        f"Datum: 2027-01-15\nArt: {art}\nSperrt: {sperrt}\n"
    )
    return text, f"{text}Unterschrift: {UNTERSCHRIFT}\n\n".encode() + programm, programm


class Updates(Kontopruefung):
    def einspielen(self, daten, fehler=False):
        datei = self.daten / "x.update"
        datei.write_bytes(daten)
        return (self.admin_fehler if fehler else self.admin)("update", "einspielen", str(datei))

    def laden(self, sitzung):
        v = HTTPSConnection("127.0.0.1", self.dienst.server_port, timeout=10, context=self.tls)
        with contextlib.closing(v):
            v.request("POST", "/v2/update/file", "{}", {"Authorization": f"Bearer {sitzung}"})
            a = v.getresponse()
            return a.status, a.read()

    def test_mit_konto_und_mit_einladung(self):
        text, daten, programm = update()
        self.assertIn("Version 1.1.0", self.einspielen(daten))
        self.assertEqual(self.ok("info", version="1.0.0")["latest"], "1.1.0")
        for sitzung in (self.konto()["session"], self.einloesen(self.einladen())["session"]):
            antwort = self.ok("update", session=sitzung)
            self.assertEqual(antwort, {"description": text, "signature": UNTERSCHRIFT})
            self.assertEqual(self.laden(sitzung), (200, programm))
        self.assertIn("1.1.0", self.admin("update", "zeigen"))
        self.assertFalse(self.dienst.laden)

    def test_nur_fuer_eingeladene(self):
        self.einspielen(update()[1])
        gast = self.einloesen(self.tagescode())["session"]
        code = self.einladen("Weg")
        weg = self.einloesen(code)["session"]
        self.admin("einladung", "sperren", "Weg")
        for sitzung, kennung in ((gast, "use_account"), ("falsch", "bad_session"), ("", "bad_session"), (weg, "revoked")):
            self.nein(kennung, "update", session=sitzung)
            status, antwort = self.laden(sitzung)
            self.assertEqual((status, json.loads(antwort)), (403, {"error": kennung}))
        self.nein("bad_session", "update/file")
        self.assertEqual(self.senden("/v2/update/file", methode="GET")[0], 404)

    def test_kein_update_und_zurueckziehen(self):
        sitzung = self.konto()["session"]
        self.nein("not_found", "update", session=sitzung)
        self.assertEqual(self.laden(sitzung)[0], 404)
        self.einspielen(update()[1])
        self.admin("version", "mindestens", "1.1.0")
        self.assertIn("Mindestversion", self.admin_fehler("update", "zurueckziehen"))
        self.ok("update", session=sitzung)
        self.admin("version", "mindestens", "aus")
        self.admin("update", "zurueckziehen")
        self.nein("not_found", "update", session=sitzung)
        self.assertIsNone(self.ok("info", version="1.0.0")["latest"])
        self.assertIn("kein Update", self.admin("update", "zeigen"))

    def test_nur_ganze_und_neuere(self):
        self.einspielen(update("1.10.0")[1])
        for daten in (
            update("1.11.0")[1][:-1],
            update("1.11.0", summe="0" * 64)[1],
            update("1.11.0", groesse=5)[1],
            update("1.11.0", art="besitzer")[1],
            update("1.11")[1],
            update("1.11.0", sperrt="alle")[1],
            b"MZ" * 1000,
            b"",
        ):
            self.assertIn("keine vollständige", self.einspielen(daten, fehler=True))
        for version in ("1.9.0", "1.10.0"):
            self.assertIn("schon da", self.einspielen(update(version)[1], fehler=True))
        self.assertIn("1.10.0", self.admin("update", "zeigen"))
        self.assertEqual([p.name for p in self.daten.glob("update*")], ["update"])

    def test_sperren_wird_durchgereicht(self):
        text, daten, _ = update(sperrt=",".join(["ab" * 32, "cd" * 32]))
        self.einspielen(daten)
        self.assertEqual(self.ok("update", session=self.konto()["session"])["description"], text)
        self.assertIn("2 frühere", self.admin("update", "zeigen"))

    def test_ueber_die_standardeingabe(self):
        with mock.patch.object(sys, "stdin", SimpleNamespace(buffer=io.BytesIO(update()[1]))):
            self.admin("update", "einspielen", "-")
        self.assertIn("1.1.0", self.admin("update", "zeigen"))

    def test_plaetze_und_bremse(self):
        self.einspielen(update()[1])
        sitzung = self.konto()["session"]
        self.dienst.laden.update(range(updates.PLAETZE))
        self.assertEqual(self.laden(sitzung)[0], 429)
        self.dienst.laden.clear()
        self.assertEqual([self.laden(sitzung)[0] for _ in range(11)], [200] * 10 + [429])
        self.assertFalse(self.dienst.laden)

    def test_abbruch_gibt_den_platz_frei(self):
        self.einspielen(update(programm=b"MZ" + bytes(20_000_000))[1])
        sitzung = self.konto()["session"]
        v = HTTPSConnection("127.0.0.1", self.dienst.server_port, timeout=10, context=self.tls)
        v.request("POST", "/v2/update/file", "{}", {"Authorization": f"Bearer {sitzung}"})
        a = v.getresponse()
        a.read(1000)
        self.assertEqual(len(self.dienst.laden), 1)
        self.assertEqual(self.laden(sitzung)[0], 429)  # je Gerät nur einer
        a.close()
        v.close()
        for _ in range(100):
            if not self.dienst.laden:
                break
            dienst.time.sleep(0.05)
        self.assertFalse(self.dienst.laden)

    def test_nie_ganz_im_speicher(self):
        self.einspielen(update(programm=b"MZ" + bytes(30_000_000))[1])
        sitzung = self.konto()["session"]
        v = HTTPSConnection("127.0.0.1", self.dienst.server_port, timeout=10, context=self.tls)
        tracemalloc.start()
        self.addCleanup(tracemalloc.stop)
        with contextlib.closing(v):
            v.request("POST", "/v2/update/file", "{}", {"Authorization": f"Bearer {sitzung}"})
            a, summe = v.getresponse(), 0
            while stueck := a.read(65536):
                summe += len(stueck)
        self.assertEqual(summe, 30_000_002)
        self.assertLess(tracemalloc.get_traced_memory()[1], 3_000_000)


if __name__ == "__main__":
    unittest.main()
