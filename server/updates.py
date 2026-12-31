"""Neue Fassungen der App: eine einzige Datei mit Beschreibung, Unterschrift des Besitzers und Programm.

Gemacht wird sie auf dem Bau-PC mit test/update.py. Der Dienst reicht sie nur weiter: Den Schlüssel dafür hat er
nicht, und die App glaubt nur der Unterschrift. Auch wer den Server übernimmt, kann also nichts Fremdes verteilen.
"""

import hashlib
import os
import re
import sys
from pathlib import Path

from ablage import Spaeter
from grund import Ablehnung, datenbank
from konten import einladung_pruefen

ANFANG = "Orange-Update 1"
FELDER = {
    "Version": r"\d{1,4}\.\d{1,4}\.\d{1,4}",
    "Groesse": r"[1-9]\d{0,9}",
    "SHA-256": r"[0-9a-f]{64}",
    "Datum": r"\d{4}-\d\d-\d\d",
    "Art": r"weitergabe",
    "Sperrt": r"-|[0-9a-f]{64}(?:,[0-9a-f]{64}){0,7}",  # gestohlene Schlüssel; das beachtet nur die App
}
MAX_KOPF = 1024
MAX_GROESSE = 200 * 1024**2
STUECK = 64 * 1024
PLAETZE = 6  # so viele laden zugleich
LANGSAMSTE = 32 * 1024  # Bytes je Sekunde, danach endet die Verbindung


def ort(daten):
    return daten / "update"


def kopf_lesen(f):
    """Beschreibung, Unterschrift und die Felder einzeln; `f` steht danach am Anfang des Programms."""
    kopf, ende, _ = f.read(MAX_KOPF).partition(b"\n\n")
    try:
        text, _, unterschrift = kopf.decode("ascii").rpartition("\nUnterschrift: ")
    except UnicodeDecodeError:
        text = unterschrift = ""
    muster = "\n".join([ANFANG, *(f"{name}: ({wert})" for name, wert in FELDER.items())])
    passt = re.fullmatch(muster, text, re.ASCII)
    if not ende or not passt or not re.fullmatch(r"[A-Za-z0-9+/]{86}==", unterschrift, re.ASCII):
        raise ValueError
    werte = dict(zip(FELDER, passt.groups()))
    werte["Groesse"] = int(werte["Groesse"])
    f.seek(len(kopf) + 2)
    return text + "\n", unterschrift, werte


# --- Was die App anfragen kann ---


def oeffnen(v):
    """Nur für Geräte mit Einladung, ob mit Konto oder ohne; der Tagescode reicht nicht."""
    with v.db(lesen=True) as db:
        einladung = db.execute(
            "SELECT e.* FROM einladung e JOIN geraet g ON g.einladung = e.id WHERE g.sitzung_abdruck = ?",
            [v.sitzung],
        ).fetchone()
        if not einladung:
            gast = db.execute("SELECT 1 FROM tagessitzung WHERE sitzung_abdruck = ?", [v.sitzung]).fetchone()
            raise Ablehnung("use_account" if gast else "bad_session")
        einladung_pruefen(einladung, v.jetzt)
    try:
        return ort(v.dienst.daten).open("rb")
    except FileNotFoundError:
        raise Ablehnung("not_found") from None


def auskunft(v):
    with oeffnen(v) as f:
        text, unterschrift, _ = kopf_lesen(f)
    return {"description": text, "signature": unterschrift}


class Stueck(Spaeter):
    """Wird erst beim Verschicken gelesen, das Programm steht also nie ganz im Speicher."""

    def __init__(self, f, groesse):
        self.f, self.groesse = f, groesse

    def lesen(self):
        stueck = self.f.read(self.groesse)
        if len(stueck) != self.groesse:
            raise OSError("Datei zu kurz")
        return stueck


def datei(v):
    """Die Sitzung steht in der Kopfzeile, die Antwort ist das Programm selbst."""
    art, _, sitzung = v.kopfzeile.partition(" ")
    if art.lower() != "bearer":
        raise Ablehnung("bad_session")
    v.anfrage = {"session": sitzung.strip()}
    f = oeffnen(v)
    v.am_ende.append(f.close)  # eine ersetzte Datei bleibt lesbar, solange sie offen ist
    groesse = kopf_lesen(f)[2]["Groesse"]
    dienst = v.dienst
    with dienst.sperre:
        if v.sitzung in dienst.laden or len(dienst.laden) >= PLAETZE:
            raise Ablehnung("slow_down", 5)
        dienst.laden.add(v.sitzung)

    def freigeben():
        with dienst.sperre:
            dienst.laden.discard(v.sitzung)

    v.am_ende.append(freigeben)
    dienst.downloads.nehmen(v.sitzung)
    dienst.verlaengern(v.verbindung, groesse // LANGSAMSTE + 30)
    ganze, rest = divmod(groesse, STUECK)
    return [Stueck(f, STUECK)] * ganze + [Stueck(f, rest)] * bool(rest)


WEGE = {"update": auskunft, "update/file": datei}


# --- orange-admin update … ---


def zahlen(version):
    return [int(teil) for teil in version.split(".")]


def vorhanden(daten):
    try:
        with ort(daten).open("rb") as f:
            return kopf_lesen(f)[2]
    except (FileNotFoundError, ValueError):
        return None


def einspielen(_, args):
    """Hält die Datenbank erst am Schluss, denn die Datei kann langsam hereinkommen."""
    neu = ort(args.daten).with_suffix(".neu")
    try:
        with sys.stdin.buffer if args.datei == Path("-") else args.datei.open("rb") as quelle:
            with neu.open("w+b") as f:
                werte = kopieren(quelle, f)
        alt = vorhanden(args.daten)
        if alt and zahlen(werte["Version"]) <= zahlen(alt["Version"]):
            sys.exit(f"{alt['Version']} ist schon da. Die neue Fassung braucht eine höhere Version.")
        neu.replace(ort(args.daten))
    except PermissionError:
        sys.exit(f"Diese Datei darf der Dienst nicht lesen. So geht es: orange-admin update einspielen - < {args.datei}")
    except ValueError:
        sys.exit("Das ist keine vollständige Update-Datei aus test/update.py.")
    except OSError as e:
        sys.exit(f"Nicht eingespielt: {e.strerror}")
    finally:
        neu.unlink(missing_ok=True)
    with datenbank(args.daten) as db:
        db.execute("INSERT OR REPLACE INTO einstellung VALUES ('version_neueste', ?)", [werte["Version"]])
    print(f"Eingespielt: Version {werte['Version']} vom {werte['Datum']}. Die Apps sehen sie nach spätestens sechs Stunden.")


def kopieren(quelle, f):
    """Schreibt nach `f` und prüft dabei Größe und Prüfsumme."""
    anzahl = 0
    while stueck := quelle.read(STUECK):
        anzahl += len(stueck)
        if anzahl > MAX_GROESSE:
            raise ValueError
        f.write(stueck)
    f.seek(0)
    werte = kopf_lesen(f)[2]
    summe, rest = hashlib.sha256(), 0
    while stueck := f.read(STUECK):
        summe.update(stueck)
        rest += len(stueck)
    if (rest, summe.hexdigest()) != (werte["Groesse"], werte["SHA-256"]):
        raise ValueError
    f.flush()
    os.fsync(f.fileno())
    return werte


def zurueckziehen(db, args):
    werte = vorhanden(args.daten)
    if not werte:
        return print("Es ist kein Update eingespielt.")
    version = werte["Version"]
    stand = dict(db.execute("SELECT name, wert FROM einstellung WHERE name LIKE 'version%'").fetchall())
    if stand.get("version_mindestens") == version:
        sys.exit(f"{version} ist die Mindestversion, ohne das Update käme niemand mehr dazu. Vorher ändern: orange-admin version mindestens")
    if stand.get("version_neueste") == version:
        db.execute("DELETE FROM einstellung WHERE name = 'version_neueste'")
    ort(args.daten).unlink()
    print(f"Version {version} wird nicht mehr verteilt. Wer sie schon hat, behält sie.")


def zeigen(db, args):
    werte = vorhanden(args.daten)
    if not werte:
        return print("Es ist kein Update eingespielt.")
    print(f"Version      {werte['Version']} vom {werte['Datum']}")
    print(f"Größe        {werte['Groesse'] / 1024**2:.1f} MB".replace(".", ","))
    print(f"Prüfsumme    {werte['SHA-256']}")
    if werte["Sperrt"] != "-":
        print(f"Sperrt       {werte['Sperrt'].count(',') + 1} frühere Schlüssel")


def befehle(oben, dazu):
    gruppe = oben.add_parser("update", help="neue Fassung der App verteilen")
    gruppe = gruppe.add_subparsers(required=True, metavar="BEFEHL")
    b = dazu(gruppe, "einspielen", einspielen, "eine Datei aus test/update.py verteilen")
    b.add_argument("datei", type=Path, help="oder - für die Standardeingabe")
    dazu(gruppe, "zurueckziehen", zurueckziehen, "nicht mehr verteilen")
    dazu(gruppe, "zeigen", zeigen, "was gerade verteilt wird")
