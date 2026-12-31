"""Sync und geteilte Skins. Der Inhalt wird nur geprüft, nie gedeutet; er liegt in sync.db."""

import hashlib
import json
import re
import shutil

from grund import Ablehnung, code_lesen, feld, neuer_code

MAX_DOKUMENT = 2 * 1024 * 1024
MAX_DOKUMENTE = 200
MAX_GELOESCHTE = 200  # so viele merkt sich der Dienst, damit andere Geräte davon erfahren
MAX_NAMEN = 20
KONTINGENT = 20 * 1024 * 1024  # je Konto
MAX_GESAMT = 2 * 1024**3  # alle Konten zusammen
FREI_BLEIBT = 1024**3  # so viel Platz bleibt auf der Platte immer frei

MAX_GETEILT = 20
TEILEN_LAENGE = 8  # rund 37 Bit, dazu eine Sitzung und eine Bremse
MAX_SKINNAME = 40

DOKUMENT = re.compile(
    r"settings|plans|matches:\d{4}-(0[1-9]|1[0-2]):[A-Za-z0-9_-]{1,40}|skin:[A-Za-z0-9_-]{1,40}", re.ASCII
)


def packen(daten):
    """So, wie es gespeichert wird. Nimmt nur, was jeder andere JSON-Leser auch wieder versteht."""
    try:
        text = json.dumps(daten, allow_nan=False, ensure_ascii=False, separators=(",", ":")).encode()
    except (ValueError, RecursionError):  # unendlich, halbe Zeichen, zu tief
        raise Ablehnung("bad_request") from None
    if len(text) > MAX_DOKUMENT:
        raise Ablehnung("too_large")
    return text


def zerlegen(v, koerper):
    """Bereitet eine große Anfrage vor, immer nur eine zur Zeit: Gelesen braucht sie ein Vielfaches
    des Speichers. Was gespeichert wird, steht danach fertig in `v.daten`."""
    try:
        anfrage = json.loads(koerper)
    except (ValueError, RecursionError):
        raise Ablehnung("bad_request") from None
    if not isinstance(anfrage, dict) or "data" not in anfrage:
        raise Ablehnung("bad_request")
    daten = anfrage.pop("data")
    v.anfrage = {name: wert for name, wert in anfrage.items() if isinstance(wert, (str, int))}
    v.titel = skinname(daten)
    v.daten = None if daten is None else packen(daten)


def skinname(daten):
    skin = daten.get("skin") if isinstance(daten, dict) else None
    name = skin.get("name") if isinstance(skin, dict) else None
    if not isinstance(name, str):
        return None
    # Der Name landet auch im Terminal des Besitzers.
    return "".join(z for z in name[:MAX_SKINNAME] if z.isprintable()).strip() or "Skin"


def platz_pruefen(v, db, dazu):
    gesamt = db.execute(
        "SELECT (SELECT coalesce(sum(groesse), 0) FROM sync.dokument)"
        " + (SELECT coalesce(sum(groesse), 0) FROM sync.geteilt)"
    ).fetchone()[0]
    if gesamt + dazu > MAX_GESAMT or shutil.disk_usage(v.dienst.daten).free < FREI_BLEIBT + dazu:
        raise Ablehnung("quota")


def daten_loeschen(db, ablage):
    for tabelle in ("dokument", "geteilt", "stand", "bericht", "verwaist"):
        db.execute(f"DELETE FROM sync.{tabelle} WHERE ablage = ?", [ablage])


def noch_da(v, ablage):
    """Nach dem Schreiben: Sitzung und sync.db sind getrennte Vorgänge, dazwischen kann jemand das Konto
    löschen. Löschen nimmt erst das Konto weg und dann die Daten, hier ist es umgekehrt: So räumt immer
    einer von beiden auf. Bricht der Dienst genau dazwischen ab, tut es der tägliche Lauf."""
    with v.db(lesen=True) as db:
        if db.execute("SELECT 1 FROM konto WHERE ablage = ?", [ablage]).fetchone():
            return
    with v.sync() as db:
        daten_loeschen(db, ablage)
    raise Ablehnung("bad_session")


def belegt(db, konto):
    return db.execute(
        "SELECT coalesce(sum(groesse), 0) FROM sync.dokument WHERE ablage = ?", [konto["ablage"]]
    ).fetchone()[0]


# --- Sync ---


def liste(v):
    konto = v.konto_lesen()
    with v.sync(lesen=True) as db:
        zeilen = db.execute(
            "SELECT name, v, groesse, daten IS NULL AS weg FROM sync.dokument WHERE ablage = ?",
            [konto["ablage"]],
        ).fetchall()
    return {
        "docs": {z["name"]: {"v": z["v"], "size": z["groesse"], "deleted": bool(z["weg"])} for z in zeilen}
    }


def holen(v):
    namen = v.anfrage.get("names")
    if not isinstance(namen, list) or len(namen) > MAX_NAMEN:
        raise Ablehnung("bad_request")
    if not all(isinstance(n, str) and DOKUMENT.fullmatch(n) for n in namen):
        raise Ablehnung("bad_request")
    fragen = ",".join("?" * len(namen))
    konto = v.konto_lesen()
    with v.sync(lesen=True) as db:
        wo = f"FROM sync.dokument WHERE ablage = ? AND name IN ({fragen})"
        was = [konto["ablage"], *namen]
        if db.execute(f"SELECT coalesce(sum(groesse), 0) {wo}", was).fetchone()[0] > v.dienst.max_klein:
            v.grosser_platz(konto["id"])
        zeilen = db.execute(f"SELECT name, v, groesse, daten IS NULL AS weg {wo}", was).fetchall()
    stuecke = [b'{"docs": {']
    for i, z in enumerate(zeilen):
        kopf = f'{", " if i else ""}{json.dumps(z["name"])}: {{"v": {z["v"]}, "data": '
        inhalt = b"null" if z["weg"] else Spaeter(v, konto["ablage"], z["name"], z["v"], z["groesse"])
        stuecke += [kopf.encode(), inhalt, b"}"]
    return [*stuecke, b"}}"]


class Spaeter:
    """Ein Dokument, das erst beim Verschicken gelesen wird: Zusammen wären es bis zu 20 MB im Speicher."""

    def __init__(self, v, ablage, name, nummer, groesse):
        self.v, self.was, self.groesse = v, [ablage, name, nummer], groesse

    def __len__(self):
        return self.groesse

    def lesen(self):
        with self.v.sync(lesen=True) as db:
            zeile = db.execute(
                "SELECT daten FROM sync.dokument WHERE ablage = ? AND name = ? AND v = ?", self.was
            ).fetchone()
        if not zeile:
            # Gerade überschrieben. Die Länge steht schon in der Kopfzeile, also bricht die Antwort ab.
            raise ConnectionAbortedError
        return zeile["daten"]


def ablegen(v):
    name, basis = feld(v.anfrage, "name"), v.anfrage.get("base")
    if not DOKUMENT.fullmatch(name) or type(basis) is not int or basis < 0:
        raise Ablehnung("bad_request")
    konto = v.konto_lesen()
    ablage = konto["ablage"]
    with v.sync() as db:
        alt = db.execute(
            "SELECT v, groesse, daten IS NULL AS weg FROM sync.dokument WHERE ablage = ? AND name = ?",
            [ablage, name],
        ).fetchone()
        stand = alt["v"] if alt else 0
        if basis != stand:
            raise Ablehnung("conflict", v=stand)
        if v.daten is None and (not alt or alt["weg"]):  # schon weg
            return {"v": stand}
        groesse = len(v.daten or b"")
        if v.daten is not None:
            anzahl = db.execute(
                "SELECT count(*) FROM sync.dokument WHERE ablage = ? AND name != ? AND daten IS NOT NULL",
                [ablage, name],
            ).fetchone()[0]
            davor = alt["groesse"] if alt else 0
            if anzahl >= MAX_DOKUMENTE or belegt(db, konto) - davor + groesse > v.dienst.kontingent:
                raise Ablehnung("quota")
            if groesse > davor:
                platz_pruefen(v, db, groesse - davor)
        # Eine Zählung für alle Dokumente des Kontos: So kommt keine Nummer je ein zweites Mal vor.
        nummer = db.execute(
            "INSERT INTO sync.stand VALUES (?, 1) ON CONFLICT DO UPDATE SET v = v + 1 RETURNING v",
            [ablage],
        ).fetchone()[0]
        db.execute(
            "INSERT OR REPLACE INTO sync.dokument (ablage, name, v, groesse, daten) VALUES (?, ?, ?, ?, ?)",
            [ablage, name, nummer, groesse, v.daten],
        )
        if v.daten is None:
            db.execute(
                "DELETE FROM sync.dokument WHERE ablage = :a AND daten IS NULL AND name NOT IN"
                " (SELECT name FROM sync.dokument WHERE ablage = :a AND daten IS NULL"
                " ORDER BY v DESC LIMIT :n)",
                {"a": ablage, "n": MAX_GELOESCHTE},
            )
    noch_da(v, ablage)
    return {"v": nummer}


# --- Geteilte Skins ---


def teilen(v):
    if not v.titel:  # kein Skin
        raise Ablehnung("bad_request")
    abdruck = hashlib.sha256(v.daten).digest()
    ablage = v.konto_lesen()["ablage"]
    with v.sync() as db:
        # Dasselbe noch einmal, etwa weil die Antwort verloren ging: derselbe Code.
        schon = db.execute(
            "SELECT code FROM sync.geteilt WHERE ablage = ? AND abdruck = ?", [ablage, abdruck]
        ).fetchone()
        if schon:
            return {"code": schon["code"]}
        anzahl = db.execute("SELECT count(*) FROM sync.geteilt WHERE ablage = ?", [ablage]).fetchone()[0]
        if anzahl >= MAX_GETEILT:
            raise Ablehnung("quota")
        platz_pruefen(v, db, len(v.daten))
        code = neuer_code(TEILEN_LAENGE)
        while db.execute("SELECT 1 FROM sync.geteilt WHERE code = ?", [code]).fetchone():
            code = neuer_code(TEILEN_LAENGE)
        db.execute(
            "INSERT INTO sync.geteilt (code, ablage, name, erstellt, groesse, abdruck, daten)"
            " VALUES (?, ?, ?, ?, ?, ?, ?)",
            [code, ablage, v.titel, v.jetzt, len(v.daten), abdruck, v.daten],
        )
    noch_da(v, ablage)
    return {"code": code}


def geteiltes_holen(v):
    code = code_lesen(feld(v.anfrage, "code"))
    konto = v.konto_lesen()
    v.dienst.geholt.nehmen(konto["id"])
    with v.sync(lesen=True) as db:
        zeile = db.execute("SELECT groesse, ablage FROM sync.geteilt WHERE code = ?", [code]).fetchone()
    with v.db(lesen=True) as db:
        von = zeile and db.execute(
            "SELECT k.name FROM konto k JOIN einladung e ON e.id = k.einladung"
            " WHERE k.ablage = ? AND NOT e.gesperrt",
            [zeile["ablage"]],
        ).fetchone()
    if not von:
        raise Ablehnung("bad_code")
    if zeile["groesse"] > v.dienst.max_klein:
        v.grosser_platz(konto["id"])
    with v.sync() as db:
        if zeile["ablage"] != konto["ablage"]:
            db.execute("UPDATE sync.geteilt SET geladen = geladen + 1 WHERE code = ?", [code])
        daten = db.execute("SELECT daten FROM sync.geteilt WHERE code = ?", [code]).fetchone()
    if not daten:  # gerade zurückgezogen
        raise Ablehnung("bad_code")
    return [b'{"by": ' + json.dumps(von["name"]).encode() + b', "data": ', daten["daten"], b"}"]


def geteilte_liste(v):
    konto = v.konto_lesen()
    with v.sync(lesen=True) as db:
        zeilen = db.execute(
            "SELECT code, name, erstellt, geladen FROM sync.geteilt WHERE ablage = ? ORDER BY erstellt, code",
            [konto["ablage"]],
        ).fetchall()
    # Unter `skins`, denn eine Antwort ist immer ein Objekt.
    return {
        "skins": [
            {"code": z["code"], "name": z["name"], "created": z["erstellt"], "loads": z["geladen"]}
            for z in zeilen
        ]
    }


def geteiltes_entfernen(v):
    code = code_lesen(feld(v.anfrage, "code"))
    konto = v.konto_lesen()
    with v.sync() as db:
        db.execute("DELETE FROM sync.geteilt WHERE code = ? AND ablage = ?", [code, konto["ablage"]])
    return {"ok": True}


WEGE = {
    "sync/list": liste,
    "sync/get": holen,
    "sync/put": ablegen,
    "share/put": teilen,
    "share/get": geteiltes_holen,
    "share/list": geteilte_liste,
    "share/remove": geteiltes_entfernen,
}
GROSS = {ablegen, teilen}  # Körper bis 3 MB, dafür die Sitzung in der Kopfzeile
