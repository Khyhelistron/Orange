"""Tests für Konten, Discord, zweiten Faktor, Sync und Teilen:  python -m unittest -q

Wie test_dienst.py gegen den laufenden Dienst auf 127.0.0.1. Discord ist nachgemacht (testdienst.py).
"""

import base64
import contextlib
import hashlib
import json
import re
import sqlite3
import ssl
import tempfile
import threading
import time
import unittest
from http.client import HTTPSConnection
from pathlib import Path
from unittest import mock

try:
    import resource
except ImportError:  # Windows
    resource = None

import ablage
import dienst
import grund
import konten
import testdienst
import verwaltung
from discord_tausch import Discord, api_pruefen
from test_dienst import TAG, Pruefung

PASSWORT = "Nudelsuppe 7"
VERIFIER = "v" * 43
ZURUECK = "http://127.0.0.1:47821/discord"
KB, MB = 1024, 1024 * 1024
ECHT = konten.SCRYPT


class Kontopruefung(Pruefung):
    def setUp(self):
        super().setUp()
        self.addCleanup(setattr, konten, "SCRYPT", ECHT)
        konten.SCRYPT = (16, 8, 1)  # die Tests sollen nicht auf scrypt warten

    def v2(self, weg, bearer=None, **felder):
        kopf = {"Authorization": f"Bearer {bearer}"} if bearer else {}
        return self.senden(f"/v2/{weg}", json.dumps(felder), kopf=kopf)

    def ok(self, weg, bearer=None, **felder):
        status, antwort = self.v2(weg, bearer, **felder)
        self.assertEqual(status, 200, antwort)
        return antwort

    def nein(self, kennung, weg, bearer=None, **felder):
        status, antwort = self.v2(weg, bearer, **felder)
        self.assertEqual(antwort["error"], kennung)
        self.assertEqual(status, dienst.STATUS[kennung])
        return antwort

    def konto(self, name="max", geraet="PC", **mehr):
        """Legt Einladung und Konto an; `code` und `recovery` stehen mit in der Antwort."""
        code = self.einladen(f"E-{name}")
        felder = {"password": PASSWORT} | mehr
        return self.ok("register", code=code, username=name, device=geraet, **felder) | {"code": code}

    def login(self, name="max", geraet="PC", passwort=PASSWORT, **mehr):
        return self.ok("login", username=name, password=passwort, device=geraet, **mehr)

    def zugleich(self, *aufrufe):
        """Führt alle im selben Moment aus und liefert die Antworten."""
        start, antworten = threading.Barrier(len(aufrufe)), [None] * len(aufrufe)

        def einer(i, aufruf):
            start.wait()
            antworten[i] = aufruf()

        faeden = [threading.Thread(target=einer, args=a) for a in enumerate(aufrufe)]
        for f in faeden:
            f.start()
        for f in faeden:
            f.join()
        return antworten

    def sql(self, befehl, *werte, sync=False):
        with (grund.syncdatenbank if sync else grund.datenbank)(self.daten) as db:
            return [tuple(z) for z in db.execute(befehl, werte).fetchall()]

    def dazwischen(self, tun):
        """Lässt `tun` laufen, während der Dienst das nächste Passwort rechnet, und nur einmal."""
        echt, einmal = self.dienst.rechner.scrypt, [tun]

        def scrypt(*was):
            if einmal:
                einmal.pop()()
            return echt(*was)

        self.dienst.rechner.scrypt = scrypt


class Registrieren(Kontopruefung):
    def test_mit_einladung(self):
        k = self.konto("Max_1")
        self.assertEqual(k["username"], "max_1")
        self.assertEqual(k["kind"], "account")
        self.assertEqual(k["valid_until"], int(self.jetzt) + 3 * TAG)
        self.assertEqual(k["server_time"], int(self.jetzt))
        self.assertRegex(k["recovery"], f"^[{grund.ZEICHEN}]{{16}}$")
        self.assertEqual(self.app("renew", session=k["session"])[1]["kind"], "account")
        self.abgelehnt("use_account", "redeem", code=k["code"], device="PC")
        self.nein("invite_used", "register", code=k["code"], username="neu", password=PASSWORT, device="B")
        self.assertEqual(self.app("logout", session=k["session"]), (200, {"ok": True}))
        self.nein("bad_session", "account", session=k["session"])

    def test_mit_sitzung_einer_einladung(self):
        code = self.einladen()
        pc = self.einloesen(code, "PC")["session"]
        laptop = self.einloesen(code, "Laptop")["session"]
        k = self.ok("register", session=pc, username="max", password=PASSWORT, device="Neuer Name")
        self.abgelehnt("bad_session", "renew", session=pc)  # ersetzt
        # Wer nur den Code hatte, bleibt angemeldet, kommt aber nicht an das Konto.
        self.assertEqual(self.app("renew", session=laptop)[1]["kind"], "invite")
        for weg in ("account", "sync/list", "share/list", "devices/remove", "delete"):
            self.nein("use_account", weg, session=laptop, id="x", username="max", password=PASSWORT)
        self.nein("invite_used", "register", session=laptop, username="b", password=PASSWORT, device="B")
        geraete = self.ok("account", session=k["session"])["devices"]
        self.assertEqual({g["name"] for g in geraete}, {"Neuer Name", "Laptop"})

    def test_tagescode_reicht_nicht(self):
        gast = self.einloesen(self.tagescode())["session"]
        self.nein("bad_session", "register", session=gast, username="max", password=PASSWORT, device="PC")
        self.nein("bad_code", "register", code=self.tagescode(), username="max", password=PASSWORT, device="PC")
        self.nein("use_account", "account", session=gast)
        self.nein("use_account", "sync/put", gast, name="plans", base=0, data=1)

    def test_namen(self):
        code = self.einladen()
        for name in ("ab", "x" * 21, "mäx", "ma x", "\u212aarl", "max\n1", "", "a.b"):
            self.nein("bad_name", "register", code=code, username=name, password=PASSWORT, device="PC")
        self.konto("moritz")
        for name in ("moritz", "MORITZ", " Moritz "):
            self.nein("name_taken", "register", code=code, username=name, password=PASSWORT, device="PC")
        self.bremse_loesen()
        # Ohne gültige Einladung erfährt niemand, welche Namen es gibt.
        self.nein("bad_code", "register", code="A" * 16, username="moritz", password=PASSWORT, device="PC")

    def test_schwache_passwoerter(self):
        code = self.einladen()
        for passwort in ("kurz", "x" * 9, "x" * 129, "Password123", "QWERTZUIOP", "aaaaaaaaaaaa", "Lang-Er-Name"):
            self.nein(
                "weak_password", "register", code=code, username="lang-er-name", password=passwort, device="PC"
            )
        self.nein("bad_request", "register", code=code, username="max", password="\ud800" * 12, device="PC")
        lang = "ä" * 64 + "ö€" * 32  # 128 Zeichen, viel mehr Bytes
        self.ok("register", code=code, username="max", password=lang, device="PC")
        self.login(passwort=lang)

    def test_abgelaufen_und_gesperrt(self):
        felder = {"username": "max", "password": PASSWORT, "device": "PC"}
        code = self.einladen("Max", "--tage", "1")
        self.admin("einladung", "sperren", "Max")
        self.nein("revoked", "register", code=code, **felder)
        self.admin("einladung", "sperren", "Max", "--aufheben")
        self.jetzt += 3 * TAG
        self.nein("expired", "register", code=code, **felder)

    def test_felder(self):
        code = self.einladen()
        gut = {"code": code, "username": "max", "password": PASSWORT, "device": "PC"}
        for anders in (
            {"session": "x"},
            {"code": None},
            {"ticket": "x"},
            {"password": None},
            {"device": ""},
            {"username": 5},
            {"username": None},
        ):
            self.nein("bad_request", "register", **gut | anders)
        self.ok("register", **gut | {"ticket": None, "session": None})  # null heißt: nicht da

    def test_zugleich(self):
        code = self.einladen()
        antworten = self.zugleich(
            *(
                lambda n=n: self.v2("register", code=code, username=f"max{n}", password=PASSWORT, device="PC")
                for n in range(4)
            )
        )
        self.assertEqual(sorted(s for s, _ in antworten), [200, 403, 403, 403])
        self.assertEqual({a.get("error") for _, a in antworten}, {None, "invite_used"})
        self.assertEqual(self.sql("SELECT count(*) FROM konto"), [(1,)])

    def test_derselbe_name_zugleich(self):
        codes = [self.einladen(str(n)) for n in range(3)]
        antworten = self.zugleich(
            *(
                lambda c=c: self.v2("register", code=c, username="max", password=PASSWORT, device="PC")
                for c in codes
            )
        )
        self.assertEqual(sorted(s for s, _ in antworten), [200, 409, 409])


class Anmelden(Kontopruefung):
    def test_login(self):
        k = self.konto()
        a = self.login("MAX", "Laptop")
        self.assertEqual((a["kind"], a["username"]), ("account", "max"))
        self.assertNotIn("recovery", a)
        self.nein("too_many_devices", "login", username="max", password=PASSWORT, device="Drittes")
        self.login("max", "PC")  # gleicher Name ersetzt
        self.nein("bad_session", "account", session=k["session"])

    def test_alles_falsche_sieht_gleich_aus(self):
        self.konto()
        with mock.patch.object(konten.hashlib, "scrypt", wraps=hashlib.scrypt) as rechnen:
            for name, passwort in (
                ("max", "falsches Passwort"),
                ("niemand", PASSWORT),
                ("ä", PASSWORT),
                ("max", ""),
                ("max", "x" * 3000),
            ):
                antwort = self.nein("bad_login", "login", username=name, password=passwort, device="PC")
                self.assertEqual(antwort, {"error": "bad_login"})
            self.assertEqual(rechnen.call_count, 5)  # auch für unbekannte Namen
            self.assertEqual(len({str(a.kwargs | {"salt": 0}) for a in rechnen.call_args_list}), 1)

    def test_zustand_erst_nach_dem_passwort(self):
        k = self.konto()
        self.admin("konto", "sperren", "Max")
        self.nein("bad_login", "login", username="max", password="falsches Passwort", device="PC")
        self.nein("revoked", "login", username="max", password=PASSWORT, device="PC")
        self.nein("revoked", "account", session=k["session"])
        self.admin("konto", "sperren", "max", "--aufheben")
        self.ok("account", session=k["session"])
        self.jetzt += 40 * TAG
        self.nein("expired", "login", username="max", password=PASSWORT, device="PC")
        self.nein("expired", "sync/list", session=k["session"])
        self.nein("expired", "sync/put", k["session"], name="plans", base=0, data=1)

    def test_umlaute_in_beiden_schreibweisen(self):
        self.konto(password="Gr\u00fc\u00dfe aus Wien")
        self.login(passwort="Gru\u0308\u00dfe aus Wien")

    def test_passwort_waehrenddessen_geaendert(self):
        k = self.konto()
        self.dazwischen(
            lambda: self.sql("UPDATE konto SET passwort = ?", self.dienst.rechner.neu(b"ein anderes"))
        )
        self.nein("bad_login", "login", username="max", password=PASSWORT, device="B")
        self.ok("account", session=k["session"])

    def test_konto_waehrenddessen_geloescht(self):
        self.konto()
        self.dazwischen(lambda: self.admin("konto", "loeschen", "max"))
        self.nein("bad_login", "login", username="max", password=PASSWORT, device="B")
        self.assertEqual(self.sql("SELECT count(*) FROM geraet"), [(0,)])

    def test_echte_scrypt_werte(self):
        self.assertEqual(ECHT, (2**15, 8, 3))
        konten.SCRYPT = ECHT
        self.konto()
        konten.SCRYPT = (16, 8, 1)  # die Werte stehen neben dem Abdruck
        self.login()
        self.assertTrue(self.sql("SELECT passwort FROM konto")[0][0].startswith("32768:8:3:"))


class Wiederherstellen(Kontopruefung):
    def test_ablauf(self):
        k = self.konto()
        laptop = self.login(geraet="Laptop")["session"]
        neu = "Ganz neues Passwort"
        code = grund.in_gruppen(k["recovery"]).lower()
        a = self.ok("recover", username="Max", recovery=code, password=neu, device="Neu")
        self.assertNotEqual(a["recovery"], k["recovery"])
        for sitzung in (k["session"], laptop):
            self.nein("bad_session", "account", session=sitzung)
        self.assertEqual([g["name"] for g in self.ok("account", session=a["session"])["devices"]], ["Neu"])
        self.nein("bad_login", "login", username="max", password=PASSWORT, device="PC")
        self.login(passwort=neu)
        self.nein("bad_code", "recover", username="max", recovery=k["recovery"], password=neu, device="PC")

    def test_falsch(self):
        k = self.konto()
        falsch = dict(username="max", recovery="A" * 16, password=PASSWORT, device="PC")
        self.nein("bad_code", "recover", **falsch)
        self.nein("bad_code", "recover", **falsch | {"username": "niemand", "recovery": k["recovery"]})
        self.nein("weak_password", "recover", **falsch | {"recovery": k["recovery"], "password": "kurz"})
        self.admin("konto", "sperren", "max")
        self.nein("revoked", "recover", **falsch | {"recovery": k["recovery"]})
        self.admin("konto", "sperren", "max", "--aufheben")
        self.ok("recover", **falsch | {"recovery": k["recovery"]})  # nichts davon hat den Code verbraucht

    def test_fremde_altsitzungen_belegen_alles(self):
        code = self.einladen()
        eigene = self.einloesen(code, "PC")["session"]
        self.einloesen(code, "Fremd")
        k = self.ok("register", session=eigene, username="max", password=PASSWORT, device="PC")
        self.app("logout", session=k["session"])
        with grund.datenbank(self.daten) as db:
            konten.geraet_anmelden(db, db.execute("SELECT * FROM einladung").fetchone(), "Fremd 2", 0)
        self.nein("too_many_devices", "login", username="max", password=PASSWORT, device="PC")
        self.ok("recover", username="max", recovery=k["recovery"], password=PASSWORT, device="PC")

    def test_zweimal_zugleich(self):
        k = self.konto()
        antworten = self.zugleich(
            *(
                lambda n=n: self.v2(
                    "recover", username="max", recovery=k["recovery"], password=PASSWORT, device=f"PC{n}"
                )
                for n in range(3)
            )
        )
        self.assertEqual(sorted(s for s, _ in antworten), [200, 403, 403])

    def test_neuer_code_auf_wunsch(self):
        k = self.konto()
        self.nein("bad_login", "recovery", session=k["session"], password="falsches Passwort")
        self.nein("bad_request", "recovery", session=k["session"])
        neu = self.ok("recovery", session=k["session"], password=PASSWORT)["recovery"]
        self.nein("bad_code", "recover", username="max", recovery=k["recovery"], password=PASSWORT, device="B")
        self.ok("recover", username="max", recovery=neu, password=PASSWORT, device="B")


class MeinKonto(Kontopruefung):
    def test_ansehen(self):
        k = self.konto()
        self.jetzt += 60
        laptop = self.login(geraet="Laptop")["session"]
        self.ok("sync/put", laptop, name="plans", base=0, data="12345")
        a = self.ok("account", session=laptop)
        geraete = a.pop("devices")
        beginn = int(self.jetzt) - 60
        self.assertEqual(
            a,
            {
                "username": "max",
                "discord": None,
                "password": True,
                "totp": False,
                "created": beginn,
                "until": int(dienst.ende_des_tages(dienst.wiener_tag(self.jetzt + 30 * TAG))),
                "max_devices": 2,
                "used": 7,
                "quota": 20 * MB,
            },
        )
        self.assertEqual([g["name"] for g in geraete], ["PC", "Laptop"])
        self.assertEqual([g["here"] for g in geraete], [False, True])
        self.assertEqual((geraete[0]["since"], geraete[0]["seen"]), (beginn, beginn))
        self.assertNotIn(k["session"], json.dumps(geraete))

    def test_geraete_abmelden(self):
        k = self.konto()
        laptop = self.login(geraet="Laptop")["session"]
        pc = next(g["id"] for g in self.ok("account", session=laptop)["devices"] if g["name"] == "PC")
        fremd = self.konto("moritz")
        self.ok("devices/remove", session=fremd["session"], id=pc)  # fremde Geräte: nichts passiert
        self.ok("account", session=k["session"])
        self.ok("devices/remove", session=laptop, id=pc)
        self.ok("devices/remove", session=laptop, id=pc)
        self.nein("bad_session", "account", session=k["session"])
        self.abgelehnt("bad_session", "renew", session=k["session"])
        wieder = self.login()["session"]
        self.ok("devices/remove", session=wieder, all_others=True)
        self.nein("bad_session", "account", session=laptop)
        self.ok("account", session=wieder)
        self.nein("bad_request", "devices/remove", session=wieder)
        self.nein("bad_request", "devices/remove", session=wieder, id=5)
        self.nein("bad_request", "devices/remove", session=wieder, all_others="ja")

    def test_passwort_aendern(self):
        k = self.konto()
        laptop = self.login(geraet="Laptop")["session"]
        neu = "Ganz neues Passwort"
        self.nein("bad_login", "password", session=laptop, old="falsches Passwort", new=neu)
        self.nein("bad_login", "password", session=laptop, old=None, new=neu)
        self.nein("weak_password", "password", session=laptop, old=PASSWORT, new="max")
        self.nein("bad_session", "password", session="x", old=PASSWORT, new=neu)
        self.ok("account", session=k["session"])
        self.ok("password", session=laptop, old=PASSWORT, new=neu)
        self.ok("account", session=laptop)
        self.nein("bad_session", "account", session=k["session"])
        self.nein("bad_login", "login", username="max", password=PASSWORT, device="PC")
        self.login(passwort=neu)

    def test_zwei_aenderungen_zugleich(self):
        k = self.konto()
        neue = ["Neues Passwort A", "Neues Passwort B"]
        antworten = self.zugleich(
            *(lambda n=n: self.v2("password", session=k["session"], old=PASSWORT, new=n) for n in neue)
        )
        gewonnen = [n for n, (s, _) in zip(neue, antworten) if s == 200]
        self.assertGreaterEqual(len(gewonnen), 1)
        gueltig = [n for n in neue if self.v2("login", username="max", password=n, device="B")[0] == 200]
        self.assertEqual(len(gueltig), 1)
        self.assertIn(gueltig[0], gewonnen)

    def test_loeschen(self):
        k = self.konto()
        s = k["session"]
        self.ok("sync/put", s, name="plans", base=0, data="GEHEIMER-PLAN")
        self.ok("share/put", s, data={"orange": 1, "skin": {"name": "GEHEIMER-SKIN"}})
        self.nein("bad_login", "delete", session=s, password="falsches Passwort")
        self.nein("bad_request", "delete", session=s, username="max")
        self.nein("bad_request", "delete", session=s, ticket="x")
        self.ok("account", session=s)
        abdruck = self.sql("SELECT passwort FROM konto")[0][0]
        self.ok("delete", session=s, password=PASSWORT)
        for weg in ("account", "sync/list", "delete", "password"):
            self.nein("bad_session", weg, session=s, password=PASSWORT, new=PASSWORT + "x")
        self.nein("bad_session", "sync/put", s, name="plans", base=0, data=1)
        self.nein("bad_login", "login", username="max", password=PASSWORT, device="PC")
        self.nein("bad_code", "recover", username="max", recovery=k["recovery"], password=PASSWORT, device="B")
        for datei in ("anmeldung.db", "sync.db"):
            inhalt = (self.daten / datei).read_bytes()
            for wort in (b"GEHEIMER", abdruck.encode()):
                self.assertFalse(wort in inhalt, (datei, wort))
        # Die Einladung ist wieder frei.
        self.ok("register", code=k["code"], username="max", password=PASSWORT, device="PC")

    def test_loeschen_geht_auch_abgelaufen(self):
        k = self.konto()
        self.jetzt += 40 * TAG
        self.nein("expired", "account", session=k["session"])
        self.ok("delete", session=k["session"], password=PASSWORT)
        self.assertIn("Noch keine", self.admin("konto", "liste"))

    def test_schreiben_waehrend_geloescht_wird(self):
        k = self.konto()
        echt = ablage.zerlegen

        def zerlegen(v, koerper):
            echt(v, koerper)
            self.admin("konto", "loeschen", "max")

        with mock.patch.object(ablage, "zerlegen", zerlegen):
            self.nein("bad_session", "sync/put", k["session"], name="plans", base=0, data=1)
        self.assertEqual(self.sql("SELECT count(*) FROM sync.dokument", sync=True), [(0,)])

    def test_volle_platte_meldet_niemanden_ab(self):
        k = self.konto()
        self.sql("CREATE TRIGGER voll BEFORE UPDATE ON geraet BEGIN SELECT RAISE(ABORT, 'voll'); END")
        self.assertEqual(self.app("renew", session=k["session"])[1]["kind"], "account")
        self.assertIn("renew: zuletzt nicht gespeichert", self.zeilen)
        self.ok("account", session=k["session"])


    def test_loeschen_zwischen_sitzung_und_schreiben(self):
        """Sitzung und Schreiben sind getrennt; auch dann bleibt nichts liegen und niemand hört „ok“."""
        for weg, felder in (
            ("sync/put", {"name": "plans", "base": 0, "data": 1}),
            ("share/put", {"data": {"skin": {"name": "a"}}}),
        ):
            k = self.konto()
            echt = ablage.noch_da

            def noch_da(v, wo):
                self.assertEqual(self.sql("SELECT count(*) FROM konto"), [(1,)])
                self.admin("konto", "loeschen", "max")
                # Der Löschende war schon fertig, als das hier dazukam.
                self.sql("INSERT INTO sync.stand VALUES (?, 1) ON CONFLICT DO NOTHING", wo, sync=True)
                echt(v, wo)

            with mock.patch.object(ablage, "noch_da", noch_da):
                self.nein("bad_session", weg, k["session"], **felder)
            for tabelle in ("dokument", "geteilt", "stand"):
                self.assertEqual(self.sql(f"SELECT count(*) FROM sync.{tabelle}", sync=True), [(0,)])
            self.sql("DELETE FROM einladung")

    def test_verwaistes_raeumt_der_taegliche_lauf_weg(self):
        k = self.konto()
        self.ok("sync/put", k["session"], name="plans", base=0, data=1)
        self.sql("INSERT INTO sync.dokument VALUES ('weg', 'plans', 1, 1, x'31')", sync=True)
        for tage, bleibt in ((0, 2), (29, 2), (1, 1)):
            self.jetzt += tage * TAG
            self.admin("sichern")
            self.assertEqual(self.sql("SELECT count(*) FROM sync.dokument", sync=True), [(bleibt,)])
        self.assertEqual(self.sql("SELECT * FROM sync.verwaist", sync=True), [])
        self.admin("einladung", "verlaengern", "E-max", "--tage", "30")
        # Loeschen, dessen zweite Hälfte ausfällt: Das Konto ist weg, die Daten folgen.
        with mock.patch.object(konten, "daten_entfernen", side_effect=sqlite3.OperationalError):
            self.ok("delete", session=k["session"], password=PASSWORT)
        self.nein("bad_session", "account", session=k["session"])
        self.assertIn("v2/delete: Daten folgen beim Aufräumen", self.zeilen)
        self.admin("sichern")
        self.assertEqual(self.sql("SELECT count(*) FROM sync.dokument", sync=True), [(0,)])

    def test_sync_haelt_keine_anmeldung_auf(self):
        k = self.konto()
        code = self.einladen("Neu")
        fertig = []
        with grund.syncdatenbank(self.daten) as db:  # hier schreibt gerade jemand
            db.execute("INSERT INTO sync.stand VALUES ('x', 1)")
            langsam = threading.Thread(
                target=lambda: fertig.append(self.v2("sync/put", k["session"], name="plans", base=0, data=1))
            )
            langsam.start()
            time.sleep(0.3)  # wartet jetzt auf sync.db
            beginn = time.monotonic()
            self.login(geraet="Laptop")
            self.assertEqual(self.app("renew", session=k["session"])[0], 200)
            self.einloesen(self.tagescode())
            self.ok("register", code=code, username="neu", password=PASSWORT, device="PC")
            self.ok("sync/list", session=k["session"])
            self.assertLess(time.monotonic() - beginn, 2)
            self.assertEqual(fertig, [])
        langsam.join()
        self.assertEqual(fertig[0][0], 200)

    def test_nie_in_beide_dateien_zugleich_schreiben(self):
        with self.assertRaises(AssertionError):
            grund.datenbank(self.daten, sync=True)

    def test_start_trotz_voller_platte(self):
        self.beenden()
        with mock.patch.object(konten, "nachraeumen", side_effect=sqlite3.OperationalError):
            self.starten()
        self.assertRegex(self.zeilen[-1], "^Aufräumen: OperationalError")
        self.konto()

    @unittest.skipUnless(resource, "nur unter Linux")
    def test_wirklich_volle_platte(self):
        k = self.konto()
        self.ok("sync/put", k["session"], name="plans", base=0, data=1)
        self.beenden()
        weich, hart = resource.getrlimit(resource.RLIMIT_FSIZE)
        resource.setrlimit(resource.RLIMIT_FSIZE, (0, hart))
        try:
            self.starten()
            self.assertEqual(self.app("renew", session=k["session"])[0], 200)
            for weg in ("account", "sync/list", "share/list", "info"):
                self.ok(weg, session=k["session"])
            self.ok("sync/get", session=k["session"], names=["plans"])
            self.nein("server_error", "sync/put", k["session"], name="settings", base=0, data=1)
        finally:
            resource.setrlimit(resource.RLIMIT_FSIZE, (weich, hart))
        self.ok("sync/put", k["session"], name="settings", base=0, data=1)


class ZweiterFaktor(Kontopruefung):
    def code(self, geheimnis, spaeter=0):
        schritt = int(self.jetzt) // 30 + spaeter
        return konten.totp_code(base64.b32decode(geheimnis), schritt)

    def einschalten(self, k):
        geheimnis = self.ok("totp/start", session=k["session"], password=PASSWORT)["secret"]
        self.ok("totp/on", session=k["session"], totp=self.code(geheimnis))
        self.jetzt += 90
        return geheimnis

    def test_rfc_6238(self):
        for zeit, code in (
            (59, "287082"),
            (1111111109, "081804"),
            (1111111111, "050471"),
            (1234567890, "005924"),
            (2000000000, "279037"),
            (20000000000, "353130"),
        ):
            self.assertEqual(konten.totp_code(b"12345678901234567890", zeit // 30), code)

    def test_ablauf(self):
        k = self.konto()
        s = k["session"]
        self.nein("bad_totp", "totp/on", session=s, totp="000000")  # nie begonnen
        self.nein("bad_login", "totp/start", session=s, password="falsches Passwort")
        start = self.ok("totp/start", session=s, password=PASSWORT)
        geheimnis = start["secret"]
        self.assertEqual(
            start["uri"], f"otpauth://totp/Orange:max?secret={geheimnis}&issuer=Orange"
        )
        self.assertEqual(len(base64.b32decode(geheimnis)), 20)
        self.assertFalse(self.ok("account", session=s)["totp"])
        self.login(geraet="B")  # noch nicht an
        self.nein("bad_totp", "totp/on", session=s, totp=self.code(geheimnis, 5))
        self.ok("totp/on", session=s, totp=self.code(geheimnis))
        self.assertTrue(self.ok("account", session=s)["totp"])

        felder = {"username": "max", "password": PASSWORT, "device": "B"}
        self.nein("totp_needed", "login", **felder)
        self.nein("totp_needed", "login", **felder, totp=None)
        self.nein("bad_login", "login", **felder | {"password": "falsches Passwort"})
        self.nein("bad_totp", "login", **felder, totp=self.code(geheimnis))  # beim Einschalten verbraucht
        self.jetzt += 30
        code = self.code(geheimnis)
        self.login(geraet="B", totp=f" {code[:3]} {code[3:]} ")
        self.nein("bad_totp", "login", **felder, totp=code)

        self.nein("bad_login", "totp/off", session=s, password="falsches Passwort")
        self.ok("totp/off", session=s, password=PASSWORT)
        self.login(geraet="B")

    def test_ein_schritt_daneben(self):
        geheimnis = self.einschalten(self.konto())
        self.login(totp=self.code(geheimnis, -1))
        self.login(totp=self.code(geheimnis, 1))
        for daneben in (-1, 0, 1):  # nichts Älteres mehr als der zuletzt benutzte
            self.nein(
                "bad_totp", "login", username="max", password=PASSWORT, device="PC", totp=self.code(geheimnis, daneben)
            )
        self.jetzt += 300
        for daneben in (-2, 2):
            self.nein(
                "bad_totp", "login", username="max", password=PASSWORT, device="PC", totp=self.code(geheimnis, daneben)
            )

    def test_derselbe_code_zugleich(self):
        geheimnis = self.einschalten(self.konto())
        felder = {"username": "max", "password": PASSWORT, "totp": self.code(geheimnis)}
        antworten = self.zugleich(*(lambda n=n: self.v2("login", **felder, device=f"G{n}") for n in range(3)))
        self.assertEqual(sorted(s for s, _ in antworten), [200, 403, 403])

    def test_neu_beginnen_laesst_den_alten_in_ruhe(self):
        k = self.konto()
        geheimnis = self.einschalten(k)
        neu = self.ok("totp/start", session=k["session"], password=PASSWORT)["secret"]
        self.login(geraet="B", totp=self.code(geheimnis))
        self.jetzt += konten.TOTP_ZEIGEN
        self.nein("bad_totp", "totp/on", session=k["session"], totp=self.code(neu))  # zu spät

    def test_recover_schaltet_aus(self):
        k = self.konto()
        self.einschalten(k)
        self.ok("recover", username="max", recovery=k["recovery"], password=PASSWORT, device="PC")
        self.login()

    def test_raten_wird_langsamer(self):
        self.einschalten(self.konto())
        felder = {"username": "max", "password": PASSWORT, "device": "PC"}
        for _ in range(5):
            self.nein("bad_totp", "login", **felder, totp="abcdef")
        wartezeiten = []
        for _ in range(12):
            status, antwort = self.v2("login", **felder, totp="abcdef")
            self.dienst.fehlversuche.zeiten.clear()
            if antwort["error"] == "slow_down":
                wartezeiten.append(int(self.kopf["Retry-After"]))
                self.jetzt += wartezeiten[-1]
        self.assertEqual(wartezeiten[:3], [1, 2, 4])

    def test_ohne_schluesseldatei_kein_neuer(self):
        self.einschalten(self.konto())
        self.beenden()
        datei = self.daten / "tagesschluessel"
        alt = datei.read_text()
        for kaputt in (None, "", "Unsinn", "ab"):
            datei.unlink(missing_ok=True)
            if kaputt is not None:
                datei.write_text(kaputt)
            with self.assertRaises(SystemExit) as e:
                self.starten()
            self.assertIn("eigene Kopie", e.exception.code)
        datei.write_text(alt)
        self.starten()


class MitDiscord(Kontopruefung):
    def setUp(self):
        super().setUp()
        self.falsch = testdienst.FalschesDiscord()
        lauf = threading.Thread(target=self.falsch.serve_forever, args=[0.05])
        lauf.start()
        self.addCleanup(lauf.join)
        self.addCleanup(self.falsch.server_close)
        self.addCleanup(self.falsch.shutdown)
        self.datei = self.daten / "discord.json"
        self.datei.write_text(
            json.dumps({"client_id": testdienst.CLIENT_ID, "client_secret": testdienst.CLIENT_SECRET})
        )
        self.dienst.discord = Discord(self.datei, self.falsch.api)

    def von(self, nutzer="lea", verifier=VERIFIER, zurueck=ZURUECK):
        """Was die App nach dem Browser schickt."""
        code = self.falsch.neuer_code(nutzer, verifier, zurueck)
        return {"code": code, "verifier": verifier, "redirect": zurueck}

    def nur_discord(self, name="lea", geraet="PC"):
        ticket = self.ok("discord/login", device=geraet, **self.von(name))["ticket"]
        return self.konto(name, geraet, password=None, ticket=ticket) | {"ticket": ticket}

    def test_neues_konto_und_wieder_anmelden(self):
        antwort = self.ok("discord/login", device="PC", **self.von())
        self.assertEqual(set(antwort), {"ticket", "name"})
        self.assertEqual(antwort["name"], "Lea")
        code = self.einladen()
        felder = {"code": code, "username": "lea", "ticket": antwort["ticket"]}
        self.nein("bad_ticket", "register", **felder, device="Anderer PC")
        self.nein("bad_ticket", "register", **felder | {"ticket": "x"}, device="PC")
        k = self.ok("register", **felder, device="PC")
        a = self.ok("account", session=k["session"])
        self.assertEqual((a["discord"], a["password"]), ("Lea", False))
        self.nein("bad_ticket", "register", **felder | {"code": self.einladen("B"), "username": "b-b"}, device="PC")
        a = self.ok("discord/login", device="Laptop", **self.von())
        self.assertEqual((a["kind"], a["username"]), ("account", "lea"))
        self.nein("bad_login", "login", username="lea", password=PASSWORT, device="PC")
        self.assertEqual(self.falsch.marken, {})  # alle widerrufen

    def test_ticket_laeuft_ab(self):
        ticket = self.ok("discord/login", device="PC", **self.von())["ticket"]
        self.jetzt += konten.TICKET_GILT
        self.nein(
            "bad_ticket", "register", code=self.einladen(), username="lea", ticket=ticket, device="PC"
        )

    def test_falsche_angaben(self):
        gut = self.von()
        for anders in (
            {"redirect": "http://127.0.0.1:47824/discord"},
            {"redirect": ZURUECK + "/"},
            {"redirect": "http://localhost:47821/discord"},
            {"verifier": "kurz"},
            {"verifier": "ä" * 43},
            {"code": "a b"},
            {"code": ""},
            {"code": None},
        ):
            self.nein("bad_request", "discord/login", device="PC", **gut | anders)
        self.nein("discord_failed", "discord/login", device="PC", **gut | {"verifier": "w" * 43})
        self.nein("discord_failed", "discord/login", device="PC", **gut)  # der Code gilt nur einmal
        self.nein(
            "discord_failed", "discord/login", device="PC", **self.von() | {"redirect": ZURUECK.replace("1/", "2/")}
        )

    def test_discord_gestoert_oder_aus(self):
        for status in (500, 302, 200, 429):
            self.falsch.kaputt = status
            self.nein("discord_failed", "discord/login", device="PC", **self.von())
        self.falsch.kaputt = None
        self.assertEqual(self.ok("info", version="1.0.0")["discord"], testdienst.CLIENT_ID)
        self.dienst.discord = Discord(self.datei, "http://127.0.0.1:1")
        self.nein("discord_failed", "discord/login", device="PC", **self.von())
        for inhalt in ("{", "[]", '{"client_id": "1"}', None):
            self.datei.write_text(inhalt) if inhalt else self.datei.unlink()
            self.assertIsNone(self.ok("info", version="1.0.0")["discord"])
            self.nein("discord_off", "discord/login", device="PC", **self.von())

    def test_nur_eigene_adressen(self):
        for adresse in ("http://discord.com/api", "http://127.0.0.1.evil.test", "ftp://127.0.0.1", "x"):
            self.assertRaises(ValueError, api_pruefen, adresse)

    def test_zweiter_faktor(self):
        k = self.konto()
        self.ok("discord/link", session=k["session"], password=PASSWORT, **self.von())
        geheimnis = base64.b32decode(self.ok("totp/start", session=k["session"], password=PASSWORT)["secret"])
        code = lambda: konten.totp_code(geheimnis, int(self.jetzt) // 30)  # noqa: E731
        self.ok("totp/on", session=k["session"], totp=code())
        self.jetzt += 60
        a = self.nein("totp_needed", "discord/login", device="B", **self.von())
        self.nein("bad_ticket", "discord/login", device="C", ticket=a["ticket"], totp=code())
        self.nein("totp_needed", "discord/login", device="B", ticket=a["ticket"])
        self.nein("bad_totp", "discord/login", device="B", ticket=a["ticket"], totp="000000")
        self.assertEqual(
            self.ok("discord/login", device="B", ticket=a["ticket"], totp=code())["username"], "max"
        )
        self.jetzt += 60
        self.nein("bad_ticket", "discord/login", device="B", ticket=a["ticket"], totp=code())
        # Ein solches Ticket legt kein Konto an, und eines dafür meldet niemanden an.
        a = self.nein("bad_totp", "discord/login", device="B", totp="000000", **self.von())
        self.nein("bad_ticket", "register", code=self.einladen(), username="neu", ticket=a["ticket"], device="B")
        neu = self.ok("discord/login", device="B", **self.von("tom"))["ticket"]
        self.nein("bad_ticket", "discord/login", device="B", ticket=neu, totp=code())
        self.bremse_loesen()
        for _ in range(5):
            self.dienst.raten_totp.zeiten.clear()
            self.nein("bad_totp", "discord/login", device="B", ticket=a["ticket"], totp="000000")
        self.nein("bad_ticket", "discord/login", device="B", ticket=a["ticket"], totp=code())

    def test_verbinden_und_loesen(self):
        k = self.konto()
        s = k["session"]
        self.nein("need_password", "discord/link", session=s, **self.von())
        self.nein("bad_login", "discord/link", session=s, password="falsches Passwort", **self.von())
        self.assertEqual(
            self.ok("discord/link", session=s, password=PASSWORT, **self.von()), {"discord": "Lea"}
        )
        self.ok("discord/link", session=s, password=PASSWORT, **self.von())  # noch einmal dasselbe
        andere = self.konto("tom")
        self.nein("discord_failed", "discord/link", session=andere["session"], password=PASSWORT, **self.von())
        self.nein("need_password", "discord/unlink", session=s)
        self.nein("bad_login", "discord/unlink", session=s, password="falsches Passwort")
        self.ok("discord/unlink", session=s, password=PASSWORT)
        self.assertIn("ticket", self.ok("discord/login", device="PC", **self.von()))
        self.ok("discord/link", session=andere["session"], password=PASSWORT, **self.von())

    def test_ohne_passwort(self):
        s = self.nur_discord()["session"]
        self.nein("need_password", "discord/unlink", session=s, password=PASSWORT)
        # Mit einer offenen App allein soll niemand sein eigenes Discord anhängen können.
        self.nein("need_password", "discord/link", session=s, **self.von("tom"))
        self.ok("discord/link", session=s, **self.von("lea"))
        self.ok("password", session=s, ticket=self.bestaetigen(s), new=PASSWORT)
        self.nein("bad_login", "password", session=s, old=None, new=PASSWORT + "x")
        self.login("lea")
        s = self.login("lea")["session"]
        self.ok("discord/unlink", session=s, password=PASSWORT)

    def bestaetigen(self, sitzung, nutzer="lea"):
        return self.ok("discord/confirm", session=sitzung, **self.von(nutzer))["ticket"]

    def test_bestaetigen_statt_passwort(self):
        k = self.nur_discord()
        s = k["session"]
        wege = {
            "password": {"new": PASSWORT},
            "delete": {},
            "totp/start": {},
            "totp/off": {},
            "recovery": {},
        }
        laptop = self.ok("discord/login", device="Laptop", **self.von())["session"]
        fremd = self.nur_discord("tom")["session"]
        anmelden = self.ok("discord/login", device="PC", **self.von("neu"))["ticket"]
        for weg, felder in wege.items():
            for mehr in ({}, {"ticket": None}, {"password": PASSWORT}, {"old": None}, {"username": "lea"}):
                self.nein("need_confirm", weg, session=s, **felder, **mehr)
            # Fremde Sitzung, fremdes Konto, andere Art, zu spät
            for ticket in ("x", self.bestaetigen(laptop), self.bestaetigen(fremd, "tom"), k["ticket"], anmelden):
                self.nein("bad_ticket", weg, session=s, ticket=ticket, **felder)
            self.nein("bad_request", weg, session=s, ticket=5, **felder)
            alt = self.bestaetigen(s)
            self.jetzt += konten.BESTAETIGUNG_GILT
            self.nein("bad_ticket", weg, session=s, ticket=alt, **felder)
            self.bremse_loesen()
            self.dienst.discordfragen.zeiten.clear()
        # Einmal gültig, und nur wenn es geklappt hat, verbraucht
        t = self.bestaetigen(s)
        self.assertIn("recovery", self.ok("recovery", session=s, ticket=t))
        self.nein("bad_ticket", "recovery", session=s, ticket=t)
        t = self.bestaetigen(s)
        self.nein("weak_password", "password", session=s, ticket=t, new="kurz")
        geheimnis = base64.b32decode(self.ok("totp/start", session=s, ticket=t)["secret"])
        self.ok("totp/on", session=s, totp=konten.totp_code(geheimnis, int(self.jetzt) // 30))
        self.nein("need_confirm", "totp/off", session=s)
        self.ok("totp/off", session=s, ticket=self.bestaetigen(s))
        t = self.bestaetigen(s)
        self.ok("delete", session=s, ticket=t)
        self.nein("bad_session", "account", session=s)
        self.assertEqual(self.sql("SELECT count(*) FROM ticket WHERE konto IS NOT NULL"), [(0,)])

    def test_bestaetigung_meldet_nicht_an(self):
        s = self.nur_discord()["session"]
        t = self.bestaetigen(s)
        self.nein("bad_ticket", "discord/login", device="PC", ticket=t, totp="000000")
        self.nein("bad_ticket", "register", code=self.einladen(), username="neu", ticket=t, device="PC")

    def test_bestaetigen_nur_mit_demselben_discord(self):
        s = self.nur_discord()["session"]
        self.nein("discord_failed", "discord/confirm", session=s, **self.von("tom"))
        self.nein("bad_session", "discord/confirm", session="x", **self.von())
        mit = self.konto()["session"]
        self.nein("discord_failed", "discord/confirm", session=mit, **self.von())  # hat gar keines
        self.assertEqual(self.sql("SELECT count(*) FROM ticket"), [(0,)])
        self.falsch.kaputt = 500
        self.nein("discord_failed", "discord/confirm", session=s, **self.von())

    def test_loeschen_ohne_passwort_geht_auch_abgelaufen_und_gesperrt(self):
        for name in ("lea", "tom"):
            s = self.nur_discord(name)["session"]
            if name == "lea":
                self.admin("konto", "sperren", name)
                kennung = "revoked"
            else:
                self.jetzt += 40 * TAG
                kennung = "expired"
            t = self.bestaetigen(s, name)
            for weg in ("password", "recovery", "totp/start", "totp/off"):  # sonst nützt es nichts
                self.nein(kennung, weg, session=s, ticket=t, new=PASSWORT)
            self.nein(kennung, "discord/login", device="PC", **self.von(name))
            self.ok("delete", session=s, ticket=t)
            self.nein("bad_session", "account", session=s)

    def test_bestaetigung_zugleich(self):
        s = self.nur_discord()["session"]
        t = self.bestaetigen(s)
        antworten = self.zugleich(*[lambda: self.v2("recovery", session=s, ticket=t)] * 3)
        self.assertEqual(sorted(x for x, _ in antworten), [200, 403, 403])

    def test_bestaetigung_endet_mit_der_sitzung(self):
        s = self.nur_discord()["session"]
        self.bestaetigen(s)
        self.app("logout", session=s)
        self.assertEqual(self.sql("SELECT count(*) FROM ticket"), [(0,)])

    def test_recover_loest_discord(self):
        k = self.nur_discord()
        self.ok("recover", username="lea", recovery=k["recovery"], password=PASSWORT, device="PC")
        self.assertIn("ticket", self.ok("discord/login", device="PC", **self.von()))

    def test_name_aus_discord(self):
        from discord_tausch import nutzer

        self.assertEqual(nutzer({"id": "1", "global_name": "a\x1b[2Jb", "username": "x"}), ("1", "a[2Jb"))
        self.assertEqual(nutzer({"id": "1", "global_name": None, "username": "x" * 99}), ("1", "x" * 32))
        self.assertEqual(nutzer({"id": "1", "username": "\n"}), ("1", "Discord"))
        for nummer in (1, "", "1 OR 1", None):
            self.assertRaises(ValueError, nutzer, {"id": nummer, "username": "x"})

    def test_wartet_nicht_mit_offener_datenbank(self):
        k = self.konto()
        gefragt, weiter = threading.Event(), threading.Event()
        echt = self.dienst.discord.wer

        def wer(anfrage):
            gefragt.set()
            weiter.wait(10)
            return echt(anfrage)

        self.dienst.discord.wer = wer
        faden = threading.Thread(target=lambda: self.v2("discord/login", device="B", **self.von()))
        faden.start()
        self.assertTrue(gefragt.wait(5))
        beginn = time.monotonic()
        self.assertEqual(self.app("renew", session=k["session"])[0], 200)
        self.assertLess(time.monotonic() - beginn, 2)
        weiter.set()
        faden.join()


class KontoBremsen(Kontopruefung):
    def falsch(self, geraet="Fremd", name="max"):
        return self.v2("login", username=name, password="falsches Passwort", device=geraet)[1]["error"]

    def test_je_adresse(self):
        k = self.konto()
        self.assertEqual([self.falsch(name=f"name{n}") for n in range(10)], ["bad_login"] * 10)
        self.nein("slow_down", "login", username="max", password=PASSWORT, device="PC")
        self.assertEqual(self.kopf["Retry-After"], "900")
        self.abgelehnt("slow_down", "redeem", code="A" * 16, device="PC")
        self.ok("account", session=k["session"])  # Angemeldete merken nichts
        self.ok("password", session=k["session"], old=PASSWORT, new=PASSWORT + "!")
        self.jetzt += 900
        self.login(passwort=PASSWORT + "!")

    def test_je_konto(self):
        k = self.konto()
        self.dienst.raten.frei = 10
        for name in ("max", "niemand"):  # unbekannte Namen genauso
            wartezeiten = []
            for _ in range(20):
                self.dienst.fehlversuche.zeiten.clear()  # jedes Mal eine andere Adresse
                if self.falsch(name=name) == "slow_down":
                    wartezeiten.append(int(self.kopf["Retry-After"]))
                    self.jetzt += wartezeiten[-1]
            self.assertEqual(wartezeiten[:4], [1, 2, 4, 8])
        for _ in range(30):
            self.dienst.fehlversuche.zeiten.clear()
            if self.falsch() == "slow_down":
                self.assertLessEqual(int(self.kopf["Retry-After"]), 30)  # nie ganz gesperrt
                self.jetzt += int(self.kopf["Retry-After"])
        self.jetzt += 30
        self.dienst.fehlversuche.zeiten.clear()
        self.assertEqual(self.falsch(), "bad_login")
        self.nein("slow_down", "login", username="max", password=PASSWORT, device="Neu")
        self.login()  # ein Gerät, das schon angemeldet war
        self.assertEqual(self.app("renew", session=k["session"])[1], {"error": "bad_session"})  # ersetzt

    def test_fremde_stehen_nicht_im_weg(self):
        """Zwölf Adressen raten, so oft sie dürfen; der Besitzer kommt trotzdem mit einem neuen PC hinein."""
        self.konto()
        for _ in range(12):
            self.dienst.anfragen.zeiten.clear()
            self.dienst.fehlversuche.zeiten.clear()
            self.assertEqual([self.falsch() for _ in range(10)], ["bad_login"] * 10)
        self.dienst.anfragen.zeiten.clear()
        self.dienst.fehlversuche.zeiten.clear()
        self.login(geraet="Neuer PC")

    def test_gleichzeitige_versuche_zaehlen_alle(self):
        self.konto()
        self.dienst.fehlversuche.zeiten["127.0.0.1"] = dienst.deque([self.jetzt] * 8, maxlen=10)
        antworten = self.zugleich(*[lambda: self.falsch()] * 4)
        self.assertEqual(sorted(antworten), ["bad_login"] * 2 + ["slow_down"] * 2)

    def test_erfolg_zaehlt_nicht_als_fehler(self):
        self.konto()
        for _ in range(12):
            self.login()
        self.assertEqual(self.dienst.fehlversuche.zeiten, {})
        self.assertEqual(self.dienst.raten.zeiten, {})

    def test_passwort_in_der_sitzung(self):
        k = self.konto()
        for _ in range(10):
            self.nein("bad_login", "recovery", session=k["session"], password="falsches Passwort")
        self.nein("slow_down", "delete", session=k["session"], password=PASSWORT)
        self.login(geraet="B")  # ein anderer Zähler
        self.jetzt += 30
        self.ok("delete", session=k["session"], password=PASSWORT)

    def test_uhr_zurueck(self):
        """Die Bremsen hängen nicht an der Uhr des Servers."""
        bremse = dienst.Bremse(1, 900)
        bremse.nehmen("a")
        dienst.uhr = lambda: self.jetzt - TAG
        with self.assertRaises(dienst.Ablehnung) as e:
            bremse.nehmen("a")
        self.assertEqual(e.exception.warten, 900)

    def test_merkt_sich_nicht_beliebig_viel(self):
        self.addCleanup(setattr, dienst, "MAX_MERKEN", dienst.MAX_MERKEN)
        dienst.MAX_MERKEN = 3
        bremse = dienst.Bremse(1, 900)
        for wer in "abcde":
            bremse.nehmen(wer)
        self.assertEqual(list(bremse.zeiten), ["c", "d", "e"])

    def test_hoechstens_zwei_rechnen(self):
        rechner = konten.Rechner()
        zugleich, hoechste, sperre = 0, 0, threading.Lock()

        def scrypt(*_, **__):
            nonlocal zugleich, hoechste
            with sperre:
                zugleich += 1
                hoechste = max(hoechste, zugleich)
            time.sleep(0.02)
            with sperre:
                zugleich -= 1
            return bytes(32)

        with mock.patch.object(konten.hashlib, "scrypt", scrypt):
            self.zugleich(*[lambda: rechner.neu(b"x")] * 12)
            self.assertEqual(hoechste, 2)
            with mock.patch.object(konten, "WARTEN_HOECHSTENS", 0.1), rechner.platz(), rechner.platz():
                with self.assertRaises(dienst.Ablehnung):  # zu lange gewartet
                    rechner.neu(b"x")
                with mock.patch.object(konten, "WARTESCHLANGE", 0), self.assertRaises(dienst.Ablehnung):
                    rechner.neu(b"x")
            rechner.neu(b"x")

    def test_rechnet_nicht_mit_offener_datenbank(self):
        k = self.konto()
        gemessen = []

        def waehrenddessen():
            beginn = time.monotonic()
            gemessen.append(self.app("renew", session=k["session"])[0])
            gemessen.append(time.monotonic() - beginn)

        neu = PASSWORT
        for weg, felder in (
            ("login", {"username": "max", "password": PASSWORT, "device": "B"}),
            ("recovery", {"session": k["session"], "password": PASSWORT}),
            ("password", {"session": k["session"], "old": PASSWORT, "new": neu}),
            ("register", {"code": self.einladen(), "username": "neu", "password": neu, "device": "C"}),
        ):
            self.dazwischen(waehrenddessen)
            self.ok(weg, **felder)
            status, dauer = gemessen
            gemessen.clear()
            self.assertEqual(status, 200, weg)
            self.assertLess(dauer, 2, weg)

    def test_verbindungen_ohne_anfrage(self):
        self.dienst.verbindungen.zeiten["127.0.0.1"] = dienst.deque([self.jetzt] * 400, maxlen=400)
        with self.assertRaises(OSError):
            self.senden("/v1/health", methode="GET")
        self.jetzt += 60
        self.assertEqual(self.senden("/v1/health", methode="GET")[0], 200)


class Abgleich(Kontopruefung):
    def setUp(self):
        super().setUp()
        self.s = self.konto()["session"]

    def ablegen(self, name="plans", basis=0, daten=None, sitzung=None):
        return self.ok("sync/put", sitzung or self.s, name=name, base=basis, data=daten)["v"]

    def test_ablauf(self):
        self.assertEqual(self.ok("sync/list", session=self.s), {"docs": {}})
        daten = {"ä": [1, 2.5, None, True, "\n\U0001f34a"], "b": {}}
        v = self.ablegen(daten=daten)
        self.assertGreater(v, 0)
        self.assertEqual(
            self.ok("sync/get", session=self.s, names=["plans", "settings", "plans"]),
            {"docs": {"plans": {"v": v, "data": daten}}},
        )
        stand = self.ok("sync/list", session=self.s)["docs"]["plans"]
        groesse = len(json.dumps(daten, ensure_ascii=False, separators=(",", ":")).encode())
        self.assertEqual(stand, {"v": v, "size": groesse, "deleted": False})
        self.assertEqual(self.nein("conflict", "sync/put", self.s, name="plans", base=0, data=1)["v"], v)
        self.assertEqual(self.nein("conflict", "sync/put", self.s, name="plans", base=v + 1, data=1)["v"], v)
        self.assertEqual(self.nein("conflict", "sync/put", self.s, name="settings", base=3, data=1)["v"], 0)
        self.assertEqual(self.ok("account", session=self.s)["used"], groesse)
        self.assertEqual(self.ok("sync/get", session=self.s, names=[]), {"docs": {}})

    def test_loeschen_und_neu_anlegen(self):
        v1 = self.ablegen(daten=1)
        v2 = self.ablegen(basis=v1)
        self.assertGreater(v2, v1)
        weg = {"v": v2, "size": 0, "deleted": True}
        self.assertEqual(self.ok("sync/list", session=self.s)["docs"]["plans"], weg)
        self.assertEqual(
            self.ok("sync/get", session=self.s, names=["plans"])["docs"]["plans"], {"v": v2, "data": None}
        )
        self.assertEqual(self.ablegen(basis=v2), v2)  # schon weg
        self.assertEqual(self.ablegen("settings"), 0)  # gab es nie
        self.assertNotIn("settings", self.ok("sync/list", session=self.s)["docs"])
        self.nein("conflict", "sync/put", self.s, name="plans", base=0, data=2)
        self.assertGreater(self.ablegen(basis=v2, daten=2), v2)

    def test_keine_nummer_kommt_wieder(self):
        """Auch nicht, wenn der Dienst ein gelöschtes Dokument längst vergessen hat."""
        with mock.patch.object(ablage, "MAX_GELOESCHTE", 1):
            nummern = []
            for name in ("skin:a", "skin:b", "skin:a", "skin:b"):
                nummern += [v := self.ablegen(name, daten=1), self.ablegen(name, basis=v)]
            self.assertEqual(nummern, sorted(set(nummern)))
            self.assertEqual(list(self.ok("sync/list", session=self.s)["docs"]), ["skin:b"])

    def test_namen(self):
        for name in ("settings", "plans", "matches:2026-12:abc_-9", "skin:a1"):
            self.ablegen(name, daten=1)
        for name in (
            *("", "Settings", "plans ", "plans\n", "matches:2026-13:a", "matches:2026-1:a", "matches:2026-12:"),
            *("matches:٢٠٢٦-12:a", "matches:2026-12:#2P", "skin:", "skin:a b", "skin:" + "x" * 41, "x", 5, None),
        ):
            self.nein("bad_request", "sync/put", self.s, name=name, base=0, data=1)
            self.nein("bad_request", "sync/get", session=self.s, names=[name])
        for namen in ("plans", None, ["plans"] * 21, {"plans": 1}):
            self.nein("bad_request", "sync/get", session=self.s, names=namen)

    def test_kaputte_anfragen(self):
        for basis in (-1, "0", None, 1.0, True):
            self.nein("bad_request", "sync/put", self.s, name="plans", base=basis, data=1)
        self.nein("bad_request", "sync/put", self.s, name="plans", base=0)  # ohne data
        kopf = {"Authorization": f"Bearer {self.s}"}
        for koerper in (
            *(b"", b"{", b"[]", b"5", b"\xff", b'{"name": "plans", "base": 0, "data": }'),
            b'{"name": "plans", "base": 0, "data": NaN}',
            b'{"name": "plans", "base": 0, "data": [1e999]}',
            b'{"name": "plans", "base": 0, "data": "\\ud800"}',
            b'{"name": "plans", "base": 0, "data": ' + b"[" * 100_000 + b"]" * 100_000 + b"}",
            b'{"name": "plans", "base": 0, "data": ' + b"9" * 5000 + b"}",
        ):
            antwort = self.senden("/v2/sync/put", koerper, kopf=kopf)
            self.assertEqual(antwort, (400, {"error": "bad_request"}), koerper[:60])
        self.assertEqual(self.ok("sync/list", session=self.s), {"docs": {}})
        self.assertEqual(self.dienst.grosse, set())  # alle Plätze wieder frei

    def test_nur_mit_eigener_sitzung(self):
        self.nein("bad_session", "sync/put", name="plans", base=0, data=1)
        self.nein("bad_session", "sync/put", session=self.s, name="plans", base=0, data=1)  # nicht im Körper
        self.nein("bad_session", "sync/put", "falsch", name="plans", base=0, data=1)
        koerper = json.dumps({"name": "plans", "base": 0, "data": 1})
        for kopf in (f"Basic {self.s}", self.s, "Bearer", "Bearer \xe4"):
            antwort = self.senden("/v2/sync/put", koerper, kopf={"Authorization": kopf})
            self.assertEqual(antwort, (403, {"error": "bad_session"}))
        self.nein("bad_session", "sync/list", session="falsch")
        self.nein("bad_request", "sync/list")
        fremd = self.konto("moritz")["session"]
        self.ablegen(daten="meins")
        self.assertEqual(self.ok("sync/get", session=fremd, names=["plans"]), {"docs": {}})
        self.assertEqual(self.ok("sync/list", session=fremd), {"docs": {}})
        self.ablegen(daten="seins", sitzung=fremd)
        self.assertEqual(self.ok("sync/get", session=self.s, names=["plans"])["docs"]["plans"]["data"], "meins")

    def test_zwei_geraete_zugleich(self):
        laptop = self.login(geraet="Laptop")["session"]
        basis = self.ablegen(daten=0)

        def einer(sitzung, wert):
            while True:  # je Konto nur eine große Anfrage zugleich
                antwort = self.v2("sync/put", sitzung, name="plans", base=basis, data=wert)
                if antwort[1].get("error") != "slow_down":
                    return antwort

        antworten = self.zugleich(lambda: einer(self.s, 1), lambda: einer(laptop, 2))
        self.assertEqual(sorted(s for s, _ in antworten), [200, 409])
        sieger = 1 if antworten[0][0] == 200 else 2
        self.assertEqual(self.ok("sync/get", session=self.s, names=["plans"])["docs"]["plans"]["data"], sieger)

    def test_groesse(self):
        gross = "x" * (2 * MB - 2)  # mit den Anführungszeichen genau 2 MB
        v = self.ablegen(daten=gross)
        self.assertEqual(self.ok("sync/get", session=self.s, names=["plans"])["docs"]["plans"]["data"], gross)
        self.assertEqual(self.dienst.grosse, set())
        self.nein("too_large", "sync/put", self.s, name="plans", base=v, data=gross + "x")
        kopf = {"Authorization": f"Bearer {self.s}"}
        for groesse in (3 * MB + 1, 5 * MB):
            with contextlib.suppress(ConnectionError, ssl.SSLError):  # mehr als 3 MB liest er nicht
                antwort = self.senden("/v2/sync/put", b" " * groesse, kopf=kopf)
                self.assertEqual(antwort, (413, {"error": "too_large"}))
        # Woanders bleibt es bei 4096 Bytes, auch mit Sitzung.
        antwort = self.senden("/v2/sync/list", b" " * 5000, kopf=kopf)
        self.assertEqual(antwort, (413, {"error": "too_large"}))

    def test_grosses_ohne_sitzung(self):
        """Wird abgenommen, aber nicht aufgehoben, und die Antwort kommt trotzdem an."""
        with mock.patch.object(ablage, "zerlegen") as zerlegen:
            antwort = self.v2("sync/put", "falsch", name="plans", base=0, data="x" * 2 * MB)
            self.assertEqual(antwort, (403, {"error": "bad_session"}))
            zerlegen.assert_not_called()

    def test_kontingent(self):
        self.dienst.kontingent = 100
        v = self.ablegen(daten="x" * 58)  # 60
        self.nein("quota", "sync/put", self.s, name="settings", base=0, data="x" * 39)
        self.ablegen("settings", daten="x" * 38)  # genau 100
        v = self.ablegen(basis=v, daten="y" * 58)
        self.nein("quota", "sync/put", self.s, name="plans", base=v, data="x" * 59)
        self.ablegen(basis=v)
        self.assertEqual(self.ok("account", session=self.s)["used"], 40)
        self.ablegen("skin:a", daten="x" * 58)

    def test_anzahl(self):
        with mock.patch.object(ablage, "MAX_DOKUMENTE", 2):
            v = self.ablegen("skin:a", daten=1)
            self.ablegen("skin:b", daten=1)
            self.nein("quota", "sync/put", self.s, name="skin:c", base=0, data=1)
            v = self.ablegen("skin:a", basis=v, daten=2)
            self.ablegen("skin:a", basis=v)
            self.ablegen("skin:c", daten=1)

    def test_platz_auf_dem_server(self):
        with mock.patch.object(ablage, "MAX_GESAMT", 10):
            v = self.ablegen(daten="x" * 8)
            self.nein("quota", "sync/put", self.s, name="settings", base=0, data=1)
            self.ablegen(basis=v, daten="kurz")  # kleiner werden geht immer
        with mock.patch.object(ablage, "FREI_BLEIBT", 2**60):
            self.nein("quota", "sync/put", self.s, name="settings", base=0, data=1)
            self.nein("quota", "share/put", self.s, data={"skin": {"name": "a"}})

    def test_viel_auf_einmal(self):
        """20 MB in einer Antwort, aber nie mehr als ein Dokument davon im Speicher."""
        namen = [f"skin:{n}" for n in range(10)]
        for n, name in enumerate(namen):
            self.ablegen(name, daten=str(n) * (2 * MB - 2))
        with mock.patch.object(ablage.Spaeter, "lesen", autospec=True, side_effect=ablage.Spaeter.lesen) as lesen:
            docs = self.ok("sync/get", session=self.s, names=namen)["docs"]
        self.assertEqual(lesen.call_count, 10)
        for n, name in enumerate(namen):
            self.assertEqual(docs[name]["data"], str(n) * (2 * MB - 2))
        self.nein("quota", "sync/put", self.s, name="plans", base=0, data="x")

    def test_waehrend_des_verschickens_ueberschrieben(self):
        v = self.ablegen(daten="alt")
        echt = ablage.Spaeter.lesen

        def lesen(selbst):
            self.sql("UPDATE sync.dokument SET v = v + 1", sync=True)
            return echt(selbst)

        with mock.patch.object(ablage.Spaeter, "lesen", lesen):
            with self.assertRaises(Exception):  # nie eine halbe Antwort, die heil aussieht
                self.v2("sync/get", session=self.s, names=["plans"])
        self.assertEqual(self.ok("sync/get", session=self.s, names=["plans"])["docs"]["plans"]["v"], v + 1)

    def test_plaetze_fuer_grosses(self):
        kopf = {"Authorization": f"Bearer {self.s}", "Content-Length": "1000"}
        verbindung = HTTPSConnection("127.0.0.1", self.dienst.server_port, timeout=10, context=self.tls)
        with contextlib.closing(verbindung):
            verbindung.putrequest("POST", "/v2/sync/put")
            for name, wert in kopf.items():
                verbindung.putheader(name, wert)
            verbindung.endheaders()  # der Körper kommt nicht
            for _ in range(100):
                if self.dienst.grosse:
                    break
                time.sleep(0.02)
            self.nein("slow_down", "sync/put", self.s, name="plans", base=0, data=1)
            self.assertEqual(self.kopf["Retry-After"], "2")
            self.ok("sync/list", session=self.s)  # Kleines geht weiter
            andere = self.konto("moritz")["session"]
            self.ablegen(daten=1, sitzung=andere)
            with mock.patch.object(dienst, "GROSSE_PLAETZE", 1):
                self.nein("slow_down", "sync/put", andere, name="settings", base=0, data=1)
        for _ in range(100):
            if not self.dienst.grosse:
                break
            time.sleep(0.02)
        self.ablegen(daten=1)

    def test_immer_nur_eine_grosse_gelesen(self):
        sitzungen = [self.s, *(self.konto(f"max{n}")["session"] for n in range(3))]
        zugleich, hoechste = 0, 0
        echt = ablage.zerlegen

        def zerlegen(*was):
            nonlocal zugleich, hoechste
            zugleich += 1
            hoechste = max(hoechste, zugleich)
            time.sleep(0.05)
            zugleich -= 1
            return echt(*was)

        with mock.patch.object(ablage, "zerlegen", zerlegen):
            antworten = self.zugleich(
                *(lambda s=s: self.v2("sync/put", s, name="plans", base=0, data=1) for s in sitzungen)
            )
        self.assertEqual([s for s, _ in antworten], [200] * 4)
        self.assertEqual(hoechste, 1)

    def test_mehr_anfragen_fuer_angemeldete(self):
        for _ in range(100):
            self.ok("sync/list", session=self.s)


class Teilen(Kontopruefung):
    def setUp(self):
        super().setUp()
        self.s = self.konto()["session"]
        self.t = self.konto("tom")["session"]

    def skin(self, name="Rot", **mehr):
        return {"orange": 1, "skin": {"name": name} | mehr, "assets": {}}

    def teilen(self, *was, sitzung=None, **mehr):
        return self.ok("share/put", sitzung or self.s, data=self.skin(*was, **mehr))["code"]

    def test_ablauf(self):
        code = self.teilen()
        self.assertRegex(code, f"^[{grund.ZEICHEN}]{{8}}$")
        self.assertEqual(self.teilen(), code)  # derselbe noch einmal
        self.assertEqual(
            self.ok("share/get", session=self.t, code=f" {code[:4]}-{code[4:].lower()}"),
            {"data": self.skin(), "by": "max"},
        )
        self.ok("share/get", session=self.s, code=code)  # der eigene zählt nicht
        self.assertEqual(
            self.ok("share/list", session=self.s),
            {"skins": [{"code": code, "name": "Rot", "created": int(self.jetzt), "loads": 1}]},
        )
        self.assertEqual(self.ok("share/list", session=self.t), {"skins": []})
        self.ok("share/remove", session=self.t, code=code)  # fremd: nichts passiert
        self.ok("share/get", session=self.t, code=code)
        self.ok("share/remove", session=self.s, code=code)
        self.nein("bad_code", "share/get", session=self.t, code=code)

    def test_nur_mit_konto(self):
        code = self.teilen()
        gast = self.einloesen(self.tagescode())["session"]
        for sitzung, kennung in ((gast, "use_account"), ("x", "bad_session")):
            self.nein(kennung, "share/get", session=sitzung, code=code)
            self.nein(kennung, "share/put", sitzung, data=self.skin())
            self.nein(kennung, "share/list", session=sitzung)

    def test_kein_skin(self):
        for daten in (None, 1, "x", [], {}, {"skin": 1}, {"skin": {}}, {"skin": {"name": 5}}):
            self.nein("bad_request", "share/put", self.s, data=daten)
        self.nein("bad_request", "share/put", self.s)
        self.nein("too_large", "share/put", self.s, data=self.skin(back="x" * 2 * MB))

    def test_hoechstzahl(self):
        with mock.patch.object(ablage, "MAX_GETEILT", 2):
            code = self.teilen("A")
            self.teilen("B")
            self.nein("quota", "share/put", self.s, data=self.skin("C"))
            self.teilen("A")
            self.ok("share/remove", session=self.s, code=code)
            self.teilen("C")

    def test_gesperrt_und_geloescht(self):
        code = self.teilen()
        self.admin("konto", "sperren", "max")
        self.nein("bad_code", "share/get", session=self.t, code=code)
        self.admin("konto", "sperren", "max", "--aufheben")
        self.ok("share/get", session=self.t, code=code)
        self.ok("delete", session=self.s, password=PASSWORT)
        self.nein("bad_code", "share/get", session=self.t, code=code)

    def test_bremse(self):
        code = self.teilen()
        for _ in range(30):
            self.nein("bad_code", "share/get", session=self.t, code="AAAAAAAA")
        self.nein("slow_down", "share/get", session=self.t, code=code)
        self.ok("share/get", session=self.s, code=code)

    def test_verwalten(self):
        self.assertEqual(self.sql("SELECT count(*) FROM sync.geteilt", sync=True), [(0,)])
        self.assertIn("Noch nichts", self.admin("geteilt", "liste"))
        code = self.teilen("Rot\x1b[2J\n")
        liste = self.admin("geteilt", "liste")
        self.assertIn(f"{code}  Rot[2J  max", liste)
        self.assertNotIn("\x1b", liste)
        self.admin("geteilt", "loeschen", code.lower())
        self.assertIn("gibt es nicht", self.admin_fehler("geteilt", "loeschen", code))
        self.nein("bad_code", "share/get", session=self.t, code=code)

    def test_grosser_skin(self):
        daten = self.skin(back="x" * (2 * MB - 100))
        code = self.ok("share/put", self.s, data=daten)["code"]
        self.assertEqual(self.ok("share/get", session=self.t, code=code)["data"], daten)


class Besitzer(Kontopruefung):
    def test_konten(self):
        self.assertIn("Noch keine", self.admin("konto", "liste"))
        k = self.konto()
        self.ok("sync/put", k["session"], name="plans", base=0, data="x" * MB)
        self.assertRegex(self.admin("konto", "liste"), r"max +E-max +gültig +1 von 2 .* 1,0 MB")
        self.assertRegex(self.admin("einladung", "liste"), r"E-max .* max\n")
        info = self.admin("konto", "info", "MAX")
        for teil in ("max, angelegt 15.01.2027", "E-max, gültig", "Passwort     ja", "Discord      nein", "PC, zuletzt"):
            self.assertIn(teil, info)
        self.assertIn("Konten       1", self.admin("uebersicht"))
        for befehl in ("info", "sperren", "passwort-ruecksetzen", "loeschen"):
            self.assertIn("Kein Konto", self.admin_fehler("konto", befehl, "niemand"))
        self.assertIn("gelöscht", self.admin("konto", "loeschen", "max"))
        self.nein("bad_session", "account", session=k["session"])
        self.assertEqual(self.sql("SELECT count(*) FROM sync.dokument", sync=True), [(0,)])

    def test_rueckfrage_beim_loeschen(self):
        self.konto()
        with mock.patch.object(verwaltung.sys, "stdin") as eingabe:
            eingabe.isatty.return_value = True
            with mock.patch("builtins.input", return_value="nein"):
                self.assertIn("Nichts gelöscht", self.admin_fehler("konto", "loeschen", "max"))
            self.admin("konto", "info", "max")
            with mock.patch("builtins.input", return_value="max"):
                self.admin("konto", "loeschen", "max")
        self.assertIn("Noch keine", self.admin("konto", "liste"))

    def test_passwort_ruecksetzen(self):
        k = self.konto()
        code = self.code_aus(self.admin("konto", "passwort-ruecksetzen", "max"))
        self.nein("bad_session", "account", session=k["session"])
        self.nein("bad_login", "login", username="max", password=PASSWORT, device="PC")
        felder = {"username": "max", "password": PASSWORT, "device": "PC"}
        self.nein("bad_code", "recover", recovery=k["recovery"], **felder)
        self.ok("recover", recovery=code, **felder)

    def test_versionen(self):
        self.assertEqual(self.ok("info", version="1.0.0"), {"discord": None, "latest": None, "minimum": None})
        self.ok("info")
        self.assertIn("ausgesperrt", self.admin_fehler("version", "mindestens", "1.0.0"))
        self.admin("version", "neueste", "1.10.0")
        self.admin("version", "mindestens", "1.9.0")
        self.assertIn("ausgesperrt", self.admin_fehler("version", "mindestens", "1.11.0"))
        self.assertIn("ausgesperrt", self.admin_fehler("version", "neueste", "aus"))
        self.assertIn("bitte wie", self.admin_fehler("version", "neueste", "1.0"))
        self.admin_fehler("version", "neueste")
        self.assertIn("1.10.0", self.admin("version"))
        self.assertEqual(self.ok("info"), {"discord": None, "latest": "1.10.0", "minimum": "1.9.0"})
        self.admin("version", "mindestens", "aus")
        self.assertIsNone(self.ok("info")["minimum"])

    def test_discord_einrichten(self):
        datei = self.daten / "discord.json"
        worte = ["discord", "einrichten", "--datei", str(datei)]
        geheim = "a" * 32
        for nummer, secret in (("123", geheim), ("1" * 18, "kurz"), ("1" * 18, "mit leer zeichen drin")):
            with mock.patch("builtins.input", return_value=nummer):
                with mock.patch("getpass.getpass", return_value=secret):
                    self.admin_fehler(*worte)
        self.assertFalse(datei.exists())
        with mock.patch("builtins.input", return_value=" 123456789012345678 "):
            with mock.patch("getpass.getpass", return_value=geheim + "\n"):
                self.assertNotIn(geheim, self.admin(*worte))
        self.dienst.discord = Discord(datei)
        self.assertEqual(self.ok("info")["discord"], "123456789012345678")
        self.assertEqual(json.loads(datei.read_text())["client_secret"], geheim)
        self.admin("discord", "aus", "--datei", str(datei))
        self.admin("discord", "aus", "--datei", str(datei))
        self.assertIsNone(self.ok("info")["discord"])

    def test_ausgabe_haelt_niemanden_auf(self):
        """Gezeigt wird erst, wenn die Datenbank wieder frei ist."""
        k = self.konto()

        class Traege:
            def write(selbst, text):
                self.assertEqual(self.app("renew", session=k["session"])[0], 200)

            def flush(selbst):
                pass

        with contextlib.redirect_stdout(Traege()):
            verwaltung.main(["--daten", str(self.daten), "einladung", "liste"])


class Umstellung(Kontopruefung):
    """Eine Datenbank vom Dienst ohne Konten (Stand 25.12.2026) geht ohne Handarbeit weiter."""

    def alte_datenbank(self):
        self.beenden()
        for datei in self.daten.glob("*.db"):
            datei.unlink()
        with contextlib.closing(sqlite3.connect(self.daten / "anmeldung.db")) as db:
            db.executescript(grund.STUFEN[0])  # genau dieser Text stand in dienst.py
            db.execute(
                "INSERT INTO einladung VALUES (7, 'Alt', ?, ?, 2, 0)",
                [grund.abdruck("A" * 16), int(self.jetzt) + 9 * TAG],
            )
            db.execute("INSERT INTO geraet VALUES (?, 7, 'PC', 1, 1)", [grund.abdruck("alte-sitzung")])
            db.execute(
                "INSERT INTO tagessitzung VALUES (?, ?)",
                [grund.abdruck("gast"), str(dienst.wiener_tag(self.jetzt))],
            )
            db.execute("UPDATE einstellung SET wert = 'aus'")
            db.commit()

    def test_alles_geht_weiter(self):
        heute = self.tagescode()
        self.alte_datenbank()
        self.starten()
        self.assertEqual(self.app("renew", session="alte-sitzung")[1]["kind"], "invite")
        self.abgelehnt("daily_off", "renew", session="gast")
        self.assertIn(heute, self.admin("tagescode", "an"))
        self.assertEqual(self.app("renew", session="gast")[0], 200)
        self.einloesen("A" * 16, "Laptop")
        k = self.ok("register", session="alte-sitzung", username="max", password=PASSWORT, device="PC")
        self.ok("sync/put", k["session"], name="plans", base=0, data=1)
        self.beenden()
        self.starten()  # ein zweites Mal ändert nichts
        self.assertEqual(self.ok("sync/get", session=k["session"], names=["plans"])["docs"]["plans"]["data"], 1)
        # Der Stand davor liegt bereit, und auch der alte Dienst könnte hier weiter schreiben.
        with contextlib.closing(sqlite3.connect(self.daten / "sicherung" / "vor-stufe-1-anmeldung.db")) as db:
            self.assertEqual(db.execute("SELECT name FROM einladung").fetchall(), [("Alt",)])
        self.sql("INSERT INTO geraet VALUES (?, ?, ?, ?, ?)", b"x", 7, "Alter Dienst", 1, 1)

    def test_ganz_oder_gar_nicht(self):
        self.alte_datenbank()
        kaputt = [grund.STUFEN[0], grund.STUFEN[1] + "CREATE TABLE konto (x);"]
        with self.assertRaises(sqlite3.OperationalError):
            grund.stufen_nehmen(self.daten, "anmeldung", kaputt)
        with contextlib.closing(sqlite3.connect(self.daten / "anmeldung.db")) as db:
            self.assertEqual(db.execute("PRAGMA user_version").fetchone(), (1,))
            self.assertFalse(db.execute("SELECT 1 FROM sqlite_master WHERE name = 'konto'").fetchall())
        self.starten()
        self.assertEqual(self.app("renew", session="alte-sitzung")[0], 200)

    def test_mehrere_zugleich(self):
        self.alte_datenbank()
        self.zugleich(*[lambda: grund.anlegen(self.daten)] * 4)
        self.starten()
        self.assertEqual(self.app("renew", session="alte-sitzung")[0], 200)

    def test_kaputter_tagesschluessel_ohne_zweiten_faktor(self):
        self.beenden()
        (self.daten / "tagesschluessel").unlink()
        self.starten()  # noch hängt nichts daran, also entsteht ein neuer
        self.assertEqual(len((self.daten / "tagesschluessel").read_text()), 64)


class Sicherung(Kontopruefung):
    def test_zurueckspielen(self):
        k = self.konto()
        self.ok("sync/put", k["session"], name="plans", base=0, data="alt")
        weg = self.konto("weg")
        self.admin("sichern")
        ordner = self.daten / "sicherung"
        self.ok("delete", session=weg["session"], password=PASSWORT)
        self.ok("sync/put", k["session"], name="settings", base=0, data="neu")
        self.konto("spaeter")
        self.admin("zurueckspielen", str(ordner / "anmeldung-2027-01-15.db"))  # der Dienst läuft weiter
        self.ok("account", session=k["session"])
        self.nein("bad_login", "login", username="spaeter", password=PASSWORT, device="PC")
        # Was gelöscht war, bleibt es, und nichts bleibt ohne Konto liegen.
        self.nein("bad_session", "account", session=weg["session"])
        self.assertEqual(self.sql("SELECT name FROM konto"), [("max",)])
        self.admin("zurueckspielen", str(ordner / "sync-2027-01-15.db"))
        self.assertEqual(list(self.ok("sync/list", session=k["session"])["docs"]), ["plans"])

    def test_ohne_anmeldung_bleibt_der_sync_liegen(self):
        """Fehlt anmeldung.db oder ist sie zu alt, sind die Sync-Daten danach noch da."""
        k = self.konto()
        self.ok("sync/put", k["session"], name="plans", base=0, data="da")
        self.ok("report", session=k["session"], text="Hilfe")
        self.admin("sichern")
        self.beenden()
        (self.daten / "anmeldung.db").unlink()
        self.starten()
        zahlen = "SELECT (SELECT count(*) FROM sync.dokument), (SELECT count(*) FROM sync.bericht)"
        self.assertEqual(self.sql(zahlen, sync=True), [(1, 1)])
        self.assertEqual(len(self.sql("SELECT * FROM sync.verwaist", sync=True)), 1)
        self.jetzt += 20 * TAG
        self.admin("zurueckspielen", str(self.daten / "sicherung" / "anmeldung-2027-01-15.db"))
        self.assertEqual(self.sql("SELECT * FROM sync.verwaist", sync=True), [])  # zählt wieder von vorn
        antwort = self.ok("sync/get", session=k["session"], names=["plans"])
        self.assertEqual(antwort["docs"]["plans"]["data"], "da")

    def test_lesen_schreibt_nicht(self):
        for offen, tabelle in ((grund.datenbank, "einstellung"), (grund.syncdatenbank, "sync.stand")):
            for befehl in (f"INSERT INTO {tabelle} VALUES ('x', 1)", f"DELETE FROM {tabelle}", "CREATE TABLE x (y)"):
                with self.assertRaisesRegex(sqlite3.OperationalError, "readonly"):
                    with offen(self.daten, lesen=True) as db:
                        db.execute(befehl)
        with self.assertRaisesRegex(sqlite3.OperationalError, "readonly"):
            with grund.datenbank(self.daten, lesen=True, sync=True) as db:
                db.execute("DELETE FROM sync.stand")

    def test_falsche_datei(self):
        k = self.konto()
        kaputt = self.daten / "anmeldung-kaputt.db"
        kaputt.write_bytes(b"Unsinn" * 1000)
        self.assertIn("beschädigt", self.admin_fehler("zurueckspielen", str(kaputt)))
        self.assertIn("Bitte eine Datei", self.admin_fehler("zurueckspielen", str(self.daten / "x-1.db")))
        self.assertIn("Bitte eine Datei", self.admin_fehler("zurueckspielen", str(self.daten / "tagesschluessel")))
        self.ok("account", session=k["session"])

    def test_kaputte_datenbank_verdraengt_keine_sicherung(self):
        self.admin("sichern")
        gut = sorted((self.daten / "sicherung").iterdir())
        self.jetzt += TAG
        with mock.patch.object(verwaltung, "pruefen", side_effect=SystemExit("beschädigt")):
            self.admin_fehler("sichern")
        self.assertEqual(sorted((self.daten / "sicherung").iterdir()), gut)  # auch nichts Halbes

    def test_nichts_geheimes(self):
        k = self.konto()
        laptop = self.login(geraet="Laptop")["session"]
        geheimnis = self.ok("totp/start", session=laptop, password=PASSWORT)["secret"]
        code = konten.totp_code(base64.b32decode(geheimnis), int(self.jetzt) // 30)
        self.ok("totp/on", session=laptop, totp=code)
        self.nein("bad_login", "login", username="max", password="GEHEIM-FALSCH", device="PC")
        self.admin("sichern")
        werte = [k["session"], laptop, k["recovery"], PASSWORT, "GEHEIM-FALSCH", geheimnis, code, "127.0.0.1"]
        suchen = [w.encode() for w in werte] + [base64.b32decode(geheimnis), k["code"].replace("-", "").encode()]
        alles = "\n".join(self.zeilen).encode()
        self.assertNotRegex(alles.decode(), r"\bmax\b")  # auch kein Name im Protokoll
        for datei in self.daten.rglob("*"):
            if datei.is_file():
                alles += datei.read_bytes()
        for wert in suchen:
            self.assertNotIn(wert, alles)


class Dateien(unittest.TestCase):
    ordner = Path(dienst.__file__).parent

    def test_einrichten_nimmt_alle_teile_mit(self):
        skript = (self.ordner / "einrichten.sh").read_text(encoding="utf-8")
        mit = set(re.search(r"DATEIEN=\((.*?)\)", skript)[1].split())
        gebraucht = {d.name for d in self.ordner.glob("*.py") if not d.name.startswith("test")}
        self.assertEqual(mit, gebraucht)

    def test_unit_fuer_discord(self):
        unit = (self.ordner / "orange-anmeldung.service").read_text(encoding="utf-8")
        self.assertIn("AF_INET", unit)
        for zeile in unit.splitlines():
            self.assertFalse(zeile.startswith(("PrivateNetwork", "IPAddressDeny")), zeile)
        self.assertIn("MemoryMax=300M", unit)

    def test_zertifikat_gilt_seit_2020(self):
        with tempfile.TemporaryDirectory() as ordner:
            dienst_zertifikat = __import__("zertifikat")
            dienst_zertifikat.erzeugen(ordner)
            z = ssl._ssl._test_decode_cert(str(Path(ordner, "zertifikat.pem")))
        self.assertEqual(z["notBefore"], "Jan  1 00:00:00 2020 GMT")
        jahre = (ssl.cert_time_to_seconds(z["notAfter"]) - time.time()) / TAG / 365
        self.assertAlmostEqual(jahre, 10, places=1)
        self.assertEqual(z["subjectAltName"], (("DNS", "orange-anmeldung"),))

    def test_jede_kennung_hat_einen_status(self):
        for datei in ("dienst.py", "konten.py", "ablage.py", "discord_tausch.py", "grund.py"):
            text = (self.ordner / datei).read_text(encoding="utf-8")
            for kennung in re.findall(r'(?:Ablehnung|ablehnen)\(\s*"(\w+)"', text):
                self.assertIn(kennung, dienst.STATUS, datei)


if __name__ == "__main__":
    unittest.main()
