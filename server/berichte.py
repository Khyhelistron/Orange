"""Fehlerberichte aus der App: annehmen, aufheben, dem Besitzer zeigen. Der Inhalt wird nie gedeutet."""

import sys

from ablage import noch_da
from grund import Ablehnung, feld, syncdatenbank
from konten import einladung_pruefen

MAX_KOERPER = 100 * 1024  # die ganze Anfrage
JE_TAG = 5  # je Einladung, und damit auch je Konto
MAX_BERICHTE = 500  # danach fallen die ältesten heraus
TAGE = 60


def absender(db, sitzung, jetzt):
    """Konto oder Einladung. Wer nur den Tagescode hat, ist niemand, dem man antworten könnte."""
    zeile = db.execute(
        "SELECT e.*, k.ablage FROM geraet g JOIN einladung e ON e.id = g.einladung"
        " LEFT JOIN konto k ON k.einladung = e.id WHERE g.sitzung_abdruck = ?",
        [sitzung],
    ).fetchone()
    if not zeile:
        gast = db.execute("SELECT 1 FROM tagessitzung WHERE sitzung_abdruck = ?", [sitzung]).fetchone()
        raise Ablehnung("use_account" if gast else "bad_session")
    einladung_pruefen(zeile, jetzt)
    return zeile


def melden(v):
    text = feld(v.anfrage, "text")
    if not text.strip():
        raise Ablehnung("bad_request")
    try:
        text.encode()
    except UnicodeEncodeError:  # halbe Zeichen
        raise Ablehnung("bad_request") from None
    with v.db(lesen=True) as db:
        von = absender(db, v.sitzung, v.jetzt)
    with v.sync() as db:
        heute = db.execute(
            "SELECT count(*) FROM sync.bericht WHERE einladung = ? AND erstellt > ?",
            [von["id"], v.jetzt - 86400],
        ).fetchone()[0]
        if heute >= JE_TAG:
            raise Ablehnung("quota")
        db.execute(
            "INSERT INTO sync.bericht (einladung, ablage, erstellt, text) VALUES (?, ?, ?, ?)",
            [von["id"], von["ablage"], v.jetzt, text],
        )
        db.execute(
            "DELETE FROM sync.bericht WHERE nr NOT IN (SELECT nr FROM sync.bericht ORDER BY nr DESC LIMIT ?)",
            [MAX_BERICHTE],
        )
    if von["ablage"]:
        noch_da(v, von["ablage"])
    return {"ok": True}


def nachraeumen(daten, jetzt):
    """Beim Start, beim täglichen Sichern und nach dem Zurückspielen: Altes. Gelöschte Konten: konten.nachraeumen."""
    with syncdatenbank(daten, lesen=True) as db:
        weg = db.execute("SELECT nr FROM sync.bericht WHERE erstellt <= ?", [jetzt - TAGE * 86400]).fetchall()
    if weg:
        with syncdatenbank(daten) as db:
            db.executemany("DELETE FROM sync.bericht WHERE nr = ?", weg)


WEGE = {"report": melden}


# --- Für orange-admin ---


def sauber(text):
    """Nur, was man sieht: Sonst könnte ein Bericht das Terminal des Besitzers steuern."""
    return "".join(z if z.isprintable() else "�" for z in text)


MIT_ABSENDER = (
    "SELECT b.*, coalesce(k.name, e.name, '-') AS von FROM sync.bericht b"
    " LEFT JOIN einladung e ON e.id = b.einladung LEFT JOIN konto k ON k.einladung = e.id"
)


def liste(db, args):
    zeilen = db.execute(f"{MIT_ABSENDER} ORDER BY b.nr DESC").fetchall()
    if not zeilen:
        return print("Keine Berichte.")
    for z in zeilen:
        erste = next((s for s in z["text"].splitlines() if s.strip()), "")
        print(f"{z['nr']:>5}  {args.zeitpunkt(z['erstellt'])}  {sauber(z['von'])[:20]:<20}  {sauber(erste)[:60]}")


def suchen(db, nr):
    zeile = db.execute(f"{MIT_ABSENDER} WHERE b.nr = ?", [nr]).fetchone()
    return zeile or sys.exit(f"Es gibt keinen Bericht {nr}.")


def zeigen(db, args):
    z = suchen(db, args.nr)
    print(f"Bericht {z['nr']} von {sauber(z['von'])}, {args.zeitpunkt(z['erstellt'])}\n")
    # Eingerückt, damit nichts darin aussehen kann wie eine Ausgabe von orange-admin.
    for zeile in z["text"].replace("\r\n", "\n").split("\n"):
        print(f"  | {sauber(zeile)}")


def loeschen(db, args):
    if not db.execute("DELETE FROM sync.bericht WHERE nr = ?", [args.nr]).rowcount:
        sys.exit(f"Es gibt keinen Bericht {args.nr}.")
    print(f"Bericht {args.nr} gelöscht.")


def befehle(oben, dazu, nummer, zeitpunkt):
    gruppe = oben.add_parser("berichte", help="Fehlerberichte aus der App").add_subparsers(
        required=True, metavar="BEFEHL"
    )
    for wort, aktion, hilfe in (
        ("liste", liste, "alle Berichte, der neueste zuerst"),
        ("zeigen", zeigen, "einen Bericht lesen"),
        ("loeschen", loeschen, "einen Bericht löschen"),
    ):
        b = dazu(gruppe, wort, aktion, hilfe)
        b.set_defaults(zeitpunkt=zeitpunkt)
        if aktion is not liste:
            b.add_argument("nr", type=nummer, metavar="NR")
