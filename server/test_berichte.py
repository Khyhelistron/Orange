"""Tests für Fehlerberichte:  python -m unittest test_berichte"""

import contextlib
import json
import re
import unittest
from pathlib import Path

import berichte
import dienst
from test_dienst import TAG
from test_konten import PASSWORT, Kontopruefung

TEXT = "Der Bot bleibt stehen.\n\nOrange 1.0.0\nProtokoll\n2027-01-15 11:59:00 app Orange 1.0.0"


class Berichte(Kontopruefung):
    def melden(self, sitzung, text=TEXT):
        return self.ok("report", session=sitzung, text=text)

    def nummern(self):
        return [n for (n,) in self.sql("SELECT nr FROM sync.bericht ORDER BY nr", sync=True)]

    def test_ablauf(self):
        k = self.konto()
        self.assertEqual(self.melden(k["session"]), {"ok": True})
        self.assertIn("1  15.01.2027 12:00  max", self.admin("berichte", "liste"))
        self.assertIn("Der Bot bleibt stehen.", self.admin("berichte", "liste"))
        gezeigt = self.admin("berichte", "zeigen", "1")
        self.assertIn("Bericht 1 von max, 15.01.2027 12:00", gezeigt)
        self.assertEqual("\n".join(z[4:] for z in gezeigt.splitlines()[2:]), TEXT)
        self.assertIn("Bericht 1 gelöscht", self.admin("berichte", "loeschen", "1"))
        self.assertEqual(self.admin("berichte", "liste"), "Keine Berichte.\n")
        self.melden(k["session"])
        self.assertEqual(self.nummern(), [2])  # keine Nummer kommt wieder

    def test_falsche_nummer(self):
        for wort in ("zeigen", "loeschen"):
            with self.assertRaises(SystemExit):
                self.admin("berichte", wort, "7")
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(None):
                self.admin("berichte", wort, "0 OR 1")

    def test_wer_darf(self):
        gast = self.einloesen(self.tagescode())["session"]
        self.nein("use_account", "report", session=gast, text=TEXT)
        self.nein("bad_session", "report", session="x" * 43, text=TEXT)
        self.nein("bad_request", "report", text=TEXT)
        eingeladen = self.einloesen(self.einladen("Moritz"), "PC")["session"]
        self.melden(eingeladen)
        self.assertIn("Moritz", self.admin("berichte", "liste"))
        self.admin("einladung", "sperren", "Moritz")
        self.nein("revoked", "report", session=eingeladen, text=TEXT)

    def test_unbrauchbares(self):
        sitzung = self.konto()["session"]
        for text in ("", " \n", None, 7, ["x"], {"a": 1}, "\ud800"):
            self.nein("bad_request", "report", session=sitzung, text=text)
        self.assertEqual(self.nummern(), [])

    def test_groesse(self):
        sitzung = self.konto()["session"]
        rest = berichte.MAX_KOERPER - len(json.dumps({"session": sitzung, "text": ""}))
        self.melden(sitzung, "x" * rest)
        self.nein("too_large", "report", session=sitzung, text="x" * (rest + 1))
        # Die anderen Wege bleiben klein.
        self.nein("too_large", "account", session=sitzung, mehr="x" * dienst.MAX_KOERPER)

    def test_fuenf_am_tag(self):
        k = self.konto()
        laptop = self.login(geraet="Laptop")["session"]
        for sitzung in (k["session"], laptop, k["session"], laptop, k["session"]):
            self.melden(sitzung)
        for sitzung in (k["session"], laptop):
            self.nein("quota", "report", session=sitzung, text=TEXT)
        self.melden(self.konto("moritz")["session"])  # jeder zählt für sich
        self.jetzt += TAG
        self.melden(self.login()["session"])

    def test_gleichzeitig_auch_nur_fuenf(self):
        sitzung = self.konto()["session"]
        for _ in range(3):
            self.melden(sitzung)
        antworten = self.zugleich(*[lambda: self.v2("report", session=sitzung, text=TEXT)] * 4)
        self.assertEqual(sorted(a[0] for a in antworten), [200, 200, 403, 403])

    def test_vor_und_nach_dem_konto_zaehlt_zusammen(self):
        eingeladen = self.einloesen(self.einladen(), "PC")["session"]
        for _ in range(berichte.JE_TAG):
            self.melden(eingeladen)
        k = self.ok("register", session=eingeladen, username="max", password=PASSWORT, device="PC")
        self.nein("quota", "report", session=k["session"], text=TEXT)
        self.ok("delete", session=k["session"], password=PASSWORT)  # nimmt auch die von davor mit
        self.assertEqual(self.nummern(), [])

    def test_hoechstens_fuenfhundert(self):
        with self.dienst_db() as db:
            db.executemany(
                "INSERT INTO sync.bericht (einladung, erstellt, text) VALUES (99, ?, 'x')",
                [[int(self.jetzt)]] * berichte.MAX_BERICHTE,
            )
        self.melden(self.konto()["session"])
        nummern = self.nummern()
        self.assertEqual((len(nummern), nummern[0], nummern[-1]), (500, 2, 501))

    def dienst_db(self):
        return dienst.syncdatenbank(self.daten)

    def test_nach_sechzig_tagen_weg(self):
        self.melden(self.konto()["session"])
        self.jetzt += 60 * TAG - 1
        self.admin("sichern")
        self.assertEqual(self.nummern(), [1])
        self.jetzt += 1
        self.admin("sichern")  # läuft täglich von selbst
        self.assertEqual(self.nummern(), [])

    def test_mit_dem_konto_geloescht(self):
        k, anderer = self.konto(), self.konto("moritz")
        self.melden(k["session"])
        self.melden(anderer["session"])
        self.admin("sichern")
        self.ok("delete", session=k["session"], password=PASSWORT)
        self.assertEqual(self.nummern(), [2])
        # Auch eine ältere Sicherung bringt ihn nicht zurück.
        sicherung = next((self.daten / "sicherung").glob("sync-*.db"))
        self.admin("zurueckspielen", str(sicherung))
        self.assertEqual(self.nummern(), [2])
        self.admin("konto", "loeschen", "moritz")
        self.assertEqual(self.nummern(), [])

    def test_steuert_das_terminal_nicht(self):
        boese = "\x1b]0;weg\x07\x1b[2J\x1b[31mrot\r\nBericht 9 gelöscht.\u202e\u2028x\x9b1m\x00\x08\tEnde\r"
        self.melden(self.konto()["session"], boese)
        for ausgabe in (self.admin("berichte", "liste"), self.admin("berichte", "zeigen", "1")):
            for z in ausgabe.replace("\n", ""):
                self.assertTrue(z.isprintable(), repr(z))
        self.assertNotRegex(ausgabe, r"(?m)^Bericht 9")
        self.assertIn("  | Bericht 9 gelöscht.", ausgabe)

    def test_nichts_im_protokoll(self):
        sitzung = self.konto()["session"]
        self.melden(sitzung, "GEHEIMER TEXT")
        self.nein("bad_request", "report", session=sitzung, text=None)
        alles = "\n".join(self.zeilen)
        self.assertIn("v2/report: ok", alles)
        self.assertNotIn("GEHEIM", alles)
        self.assertNotIn(sitzung, alles)

    def test_jede_kennung_hat_einen_status(self):
        text = Path(berichte.__file__).read_text(encoding="utf-8")
        for kennung in re.findall(r'Ablehnung\("(\w+)"', text):
            self.assertIn(kennung, dienst.STATUS)


if __name__ == "__main__":
    unittest.main()
