"""orange-admin: Verwaltung des Anmeldedienstes auf der Befehlszeile des Servers."""

import argparse
import getpass
import io
import json
import os
import re
import shutil
import sqlite3
import ssl
import sys
from contextlib import closing, redirect_stdout
from datetime import datetime, timedelta
from pathlib import Path

import berichte
import dienst
import konten
import updates
from dienst import DATEN, EINSTELLUNGEN, WIEN, ende_des_tages, wiener_tag
from grund import abdruck, anlegen, code_lesen, datenbank, in_gruppen, neuer_code, syncdatenbank

SICHERUNGEN = 14
SYNC_SICHERUNGEN = 2  # die können groß sein
MAX_TAGE = 3650


def jetzt():
    return int(dienst.uhr())


# --- Ein- und Ausgabe ---


def datum(text):
    for form in ("%Y-%m-%d", "%d.%m.%Y"):
        try:
            return datetime.strptime(text, form).date()
        except ValueError:
            pass
    raise argparse.ArgumentTypeError(f"„{text}“ ist kein Datum wie 31.12.2027 oder 2027-12-31")


def zahl(kleinste, groesste):
    def lesen(text):
        if not text.isdecimal() or not kleinste <= int(text) <= groesste:
            raise argparse.ArgumentTypeError(f"bitte eine Zahl von {kleinste} bis {groesste}")
        return int(text)

    return lesen


def name(text):
    text = text.strip()
    if not 1 <= len(text) <= 60 or not text.isprintable():
        raise argparse.ArgumentTypeError("bitte 1 bis 60 gewöhnliche Zeichen")
    return text


def zeitpunkt(sekunden):
    return f"{datetime.fromtimestamp(sekunden, WIEN):%d.%m.%Y %H:%M}"


def letzter_tag(gueltig_bis):
    """Gespeichert ist die Mitternacht danach."""
    return f"{wiener_tag(gueltig_bis - 1):%d.%m.%Y}"


def geraete_zahl(anzahl):
    return "1 Gerät" if anzahl == 1 else f"{anzahl} Geräte"


def version(text):
    if text != "aus" and not re.fullmatch(r"\d{1,4}\.\d{1,4}\.\d{1,4}", text, re.ASCII):
        raise argparse.ArgumentTypeError("bitte wie 1.4.0, oder „aus“")
    return text


def zahlen(version):
    return [int(teil) for teil in version.split(".")]


def groesse(anzahl):
    return f"{anzahl / 1024**2:.1f} MB".replace(".", ",")


def tabelle(kopf, zeilen):
    zeilen = [kopf, *zeilen]
    breiten = [max(map(len, spalte)) for spalte in zip(*zeilen)]
    for zeile in zeilen:
        print("  ".join(wert.ljust(b) for wert, b in zip(zeile, breiten)).rstrip())


def einladung_suchen(db, gesucht):
    zeile = db.execute("SELECT * FROM einladung WHERE name = ?", [gesucht]).fetchone()
    return zeile or sys.exit(f"Keine Einladung mit dem Namen „{gesucht}“.")


def konto_suchen(db, gesucht):
    zeile = db.execute("SELECT * FROM konto WHERE name = ?", [gesucht.strip().lower()]).fetchone()
    return zeile or sys.exit(f"Kein Konto mit dem Namen „{gesucht}“.")


def ablauf(args):
    heute = wiener_tag(jetzt())
    tag = args.bis or heute + timedelta(days=args.tage)
    if tag < heute:
        sys.exit("Dieses Datum ist schon vorbei.")
    if tag > heute + timedelta(days=MAX_TAGE):
        sys.exit("Höchstens zehn Jahre im Voraus.")
    return ende_des_tages(tag)


# --- Befehle ---


def einladung_neu(db, args):
    code = neuer_code()
    bis = ablauf(args)
    if db.execute("SELECT 1 FROM einladung WHERE name = ?", [args.name]).fetchone():
        sys.exit(f"„{args.name}“ gibt es schon.")
    db.execute(
        "INSERT INTO einladung (name, code_abdruck, gueltig_bis, max_geraete) VALUES (?, ?, ?, ?)",
        [args.name, abdruck(code), bis, args.geraete],
    )
    print(f"Einladung für {args.name}, gültig bis {letzter_tag(bis)}, {geraete_zahl(args.geraete)}:\n")
    print(f"    {in_gruppen(code)}\n")
    print("Der Code wird nur jetzt angezeigt.")


def einladung_liste(db, args):
    zeilen = db.execute(
        """SELECT e.*, count(g.name) AS geraete, max(g.zuletzt) AS zuletzt, k.name AS konto
           FROM einladung e LEFT JOIN geraet g ON g.einladung = e.id
           LEFT JOIN konto k ON k.einladung = e.id
           GROUP BY e.id ORDER BY e.name"""
    ).fetchall()
    if not zeilen:
        return print("Noch keine Einladungen.")
    tabelle(
        ("NAME", "STATUS", "GÜLTIG BIS", "GERÄTE", "ZULETZT", "KONTO"),
        [
            (
                z["name"],
                zustand(z),
                letzter_tag(z["gueltig_bis"]),
                f"{z['geraete']} von {z['max_geraete']}",
                zeitpunkt(z["zuletzt"]) if z["zuletzt"] else "-",
                z["konto"] or "-",
            )
            for z in zeilen
        ],
    )


def zustand(einladung):
    if einladung["gesperrt"]:
        return "gesperrt"
    return "gültig" if einladung["gueltig_bis"] > jetzt() else "abgelaufen"


def einladung_verlaengern(db, args):
    zeile = einladung_suchen(db, args.name)
    bis = ablauf(args)
    if bis <= zeile["gueltig_bis"]:
        sys.exit(f"{zeile['name']} ist schon bis {letzter_tag(zeile['gueltig_bis'])} eingeladen.")
    db.execute("UPDATE einladung SET gueltig_bis = ? WHERE id = ?", [bis, zeile["id"]])
    print(f"{zeile['name']}: gültig bis {letzter_tag(bis)}.")
    if zeile["gesperrt"]:
        print("Die Einladung ist weiterhin gesperrt.")


def einladung_sperren(db, args):
    zeile = einladung_suchen(db, args.name)
    db.execute("UPDATE einladung SET gesperrt = ? WHERE id = ?", [not args.aufheben, zeile["id"]])
    print(f"{zeile['name']}: {'Sperre aufgehoben' if args.aufheben else 'gesperrt'}.")


def geraete_liste(db, args):
    einladung = einladung_suchen(db, args.name)
    zeilen = db.execute(
        "SELECT * FROM geraet WHERE einladung = ? ORDER BY angemeldet", [einladung["id"]]
    ).fetchall()
    if not zeilen:
        return print(f"{einladung['name']} hat kein Gerät angemeldet.")
    tabelle(
        ("GERÄT", "ANGEMELDET", "ZULETZT"),
        [(z["name"], zeitpunkt(z["angemeldet"]), zeitpunkt(z["zuletzt"])) for z in zeilen],
    )


def geraete_abmelden(db, args):
    einladung = einladung_suchen(db, args.name)
    if args.alle:
        anzahl = db.execute("DELETE FROM geraet WHERE einladung = ?", [einladung["id"]]).rowcount
        return print(f"{einladung['name']}: {geraete_zahl(anzahl)} abgemeldet.")
    anzahl = db.execute(
        "DELETE FROM geraet WHERE einladung = ? AND name = ?", [einladung["id"], args.geraet]
    ).rowcount
    if not anzahl:
        sys.exit(f"{einladung['name']} hat kein Gerät mit dem Namen „{args.geraet}“.")
    print(f"{einladung['name']}: „{args.geraet}“ abgemeldet.")


def konto_liste(db, args):
    zeilen = db.execute(
        """SELECT k.*, e.name AS einladung_name, e.gesperrt, e.gueltig_bis, e.max_geraete,
                  (SELECT count(*) FROM geraet g WHERE g.einladung = e.id) AS geraete,
                  (SELECT max(zuletzt) FROM geraet g WHERE g.einladung = e.id) AS zuletzt
           FROM konto k JOIN einladung e ON e.id = k.einladung ORDER BY k.name"""
    ).fetchall()
    if not zeilen:
        return print("Noch keine Konten.")
    tabelle(
        ("KONTO", "EINLADUNG", "STATUS", "GERÄTE", "ZULETZT", "SYNC"),
        [
            (
                z["name"],
                z["einladung_name"],
                zustand(z),
                f"{z['geraete']} von {z['max_geraete']}",
                zeitpunkt(z["zuletzt"]) if z["zuletzt"] else "-",
                groesse(dienst.ablage.belegt(db, z)),
            )
            for z in zeilen
        ],
    )


def konto_info(db, args):
    konto = konto_suchen(db, args.name)
    einladung = konten.einladung_von(db, konto)
    geteilt = db.execute(
        "SELECT count(*) FROM sync.geteilt WHERE ablage = ?", [konto["ablage"]]
    ).fetchone()[0]
    print(f"Konto        {konto['name']}, angelegt {zeitpunkt(konto['erstellt'])}")
    bis = letzter_tag(einladung["gueltig_bis"])
    print(f"Einladung    {einladung['name']}, {zustand(einladung)}, letzter Tag {bis}")
    print(f"Passwort     {'ja' if konto['passwort'] else 'nein'}")
    print(f"Discord      {konto['discord_name'] or 'nein'}")
    print(f"2. Faktor    {'ja' if konto['totp'] else 'nein'}")
    print(f"Sync         {groesse(dienst.ablage.belegt(db, konto))}, {geteilt} geteilte Skins")
    for g in db.execute(
        "SELECT g.*, s.konto FROM geraet g LEFT JOIN kontositzung s USING (sitzung_abdruck)"
        " WHERE einladung = ? ORDER BY angemeldet",
        [einladung["id"]],
    ):
        ohne = "" if g["konto"] else ", nur mit Code"
        print(f"Gerät        {g['name']}, zuletzt {zeitpunkt(g['zuletzt'])}{ohne}")


def konto_sperren(db, args):
    konto = konto_suchen(db, args.name)
    args.name = konten.einladung_von(db, konto)["name"]
    einladung_sperren(db, args)


def konto_ruecksetzen(db, args):
    konto = konto_suchen(db, args.name)
    konten.konto_schliessen(db, konto)
    code = neuer_code()
    db.execute(
        "UPDATE konto SET passwort = NULL, wiederherstellung = ? WHERE id = ?", [abdruck(code), konto["id"]]
    )
    print(f"{konto['name']}: altes Passwort ungültig, Geräte abgemeldet, Discord und 2. Faktor gelöst.")
    print("Neuer Wiederherstellungscode, in der App unter „Passwort vergessen“ einzugeben:\n")
    print(f"    {in_gruppen(code)}\n")
    print("Der Code wird nur jetzt angezeigt.")


def konto_loeschen(db, args):
    konto = konto_suchen(db, args.name)
    konten.konto_entfernen(args.daten, db, konto, jetzt())
    args.danach = lambda: konten.daten_entfernen(args.daten, konto)
    print(f"{konto['name']}: Konto, Sync-Daten und geteilte Skins gelöscht.")
    print("Die Einladung gilt weiter und kann ein neues Konto anlegen. Soll sie das nicht: sperren.")


def geteilt_liste(db, args):
    zeilen = db.execute(
        "SELECT s.*, k.name AS von FROM sync.geteilt s JOIN konto k ON k.ablage = s.ablage"
        " ORDER BY s.erstellt"
    ).fetchall()
    if not zeilen:
        return print("Noch nichts geteilt.")
    tabelle(
        ("CODE", "SKIN", "VON", "GETEILT", "GRÖSSE", "GELADEN"),
        [
            (z["code"], z["name"], z["von"], zeitpunkt(z["erstellt"]), groesse(z["groesse"]), str(z["geladen"]))
            for z in zeilen
        ],
    )


def geteilt_loeschen(db, args):
    code = code_lesen(args.code)
    if not db.execute("DELETE FROM sync.geteilt WHERE code = ?", [code]).rowcount:
        sys.exit("Diesen Code gibt es nicht.")
    print(f"{code} gelöscht.")


def versionen(db, args):
    if args.was:
        stelle = f"version_{args.was}"
        if args.version == "aus":
            db.execute("DELETE FROM einstellung WHERE name = ?", [stelle])
        else:
            db.execute("INSERT OR REPLACE INTO einstellung VALUES (?, ?)", [stelle, args.version])
    werte = dict(
        db.execute("SELECT substr(name, 9), wert FROM einstellung WHERE name LIKE 'version%'").fetchall()
    )
    neueste, mindestens = werte.get("neueste"), werte.get("mindestens")
    if mindestens and (not neueste or zahlen(mindestens) > zahlen(neueste)):
        sys.exit("„mindestens“ darf nicht über „neueste“ liegen, sonst wären alle ausgesperrt.")
    print(f"Neueste Version  {neueste or '-'}")
    print(f"Mindestens       {mindestens or '-'}")


def discord(_, args):
    """Läuft als root, denn der Dienst selbst darf seine Einstellungen nicht ändern."""
    if args.was == "aus":
        args.datei.unlink(missing_ok=True)
        return print("Discord ist abgeschaltet. Verknüpfungen bleiben gespeichert.")
    print("Beides steht im Discord-Entwicklerportal bei der App unter „OAuth2“.")
    nummer = input("Client ID: ").strip()
    if not re.fullmatch(r"\d{17,20}", nummer, re.ASCII):
        sys.exit("Die Client ID besteht aus 17 bis 20 Ziffern.")
    secret = getpass.getpass("Client Secret (wird nicht angezeigt): ").strip()
    if not re.fullmatch(r"[A-Za-z0-9_-]{16,100}", secret):
        sys.exit("Das sieht nicht wie ein Client Secret aus.")
    neu = args.datei.with_suffix(".neu")
    neu.unlink(missing_ok=True)
    with open(os.open(neu, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as f:
        json.dump({"client_id": nummer, "client_secret": secret}, f)
    if hasattr(os, "geteuid") and os.geteuid() == 0:
        shutil.chown(neu, "root", args.gruppe)
        neu.chmod(0o640)
    neu.replace(args.datei)
    print("Discord ist eingerichtet und gilt sofort, ohne Neustart.")


def tagescode(db, args):
    if args.was != "zeigen":
        db.execute("UPDATE einstellung SET wert = ? WHERE name = 'tagescode'", [args.was])
    if not dienst.tagescode_an(db):
        return print("Der Tagescode ist abgeschaltet. Einschalten: orange-admin tagescode an")
    heute = wiener_tag(jetzt())
    print(f"Tagescode für den {heute:%d.%m.%Y}, gültig bis Mitternacht:\n")
    print(f"    {in_gruppen(dienst.tagescode(args.schluessel, heute))}")


def uebersicht(db, args):
    alle = [zustand(z) for z in db.execute("SELECT * FROM einladung")]
    geraete, frisch = db.execute(
        "SELECT count(*), count(*) FILTER (WHERE zuletzt > ?) FROM geraet", [jetzt() - 86400]
    ).fetchone()
    heute = db.execute(
        "SELECT count(*) FROM tagessitzung WHERE tag = ?", [str(wiener_tag(jetzt()))]
    ).fetchone()[0]
    sicherungen = sorted((args.daten / "sicherung").glob("anmeldung-*.db"))
    arten = ", ".join(f"{alle.count(a)} {a}" for a in ("gültig", "abgelaufen", "gesperrt"))
    print(f"Einladungen  {arten}")
    print(f"Geräte       {geraete} angemeldet, {frisch} davon in den letzten 24 Stunden gesehen")
    zahl_konten = db.execute("SELECT count(*) FROM konto").fetchone()[0]
    dateien = [args.daten / n for n in ("anmeldung.db", "sync.db")]
    print(f"Konten       {zahl_konten}")
    print(f"Speicher     {groesse(sum(d.stat().st_size for d in dateien))} ohne Sicherungen")
    print(f"Tagescode    {'an' if dienst.tagescode_an(db) else 'aus'}, heute {heute} Anmeldungen")
    print(f"Sicherung    {zeitpunkt(sicherungen[-1].stat().st_mtime) if sicherungen else 'noch keine'}")


def sichern(_, args):
    ordner = args.daten / "sicherung"
    ordner.mkdir(exist_ok=True)
    # Das Schreibrecht halten, währenddessen ändert also niemand etwas. Die Datei ist klein.
    with datenbank(args.daten):
        kopieren(args.daten / "anmeldung.db", ordner, SICHERUNGEN)
    konten.nachraeumen(args.daten, jetzt())
    berichte.nachraeumen(args.daten, jetzt())
    # Diese kann groß sein: in Stücken und ohne jemanden aufzuhalten.
    sync = args.daten / "sync.db"
    if shutil.disk_usage(ordner).free < sync.stat().st_size + dienst.ablage.FREI_BLEIBT:
        sys.exit("Zu wenig Platz auf der Platte, Sync-Daten nicht gesichert.")
    kopieren(sync, ordner, SYNC_SICHERUNGEN, pages=1000, sleep=0.01)


def kopieren(datei, ordner, behalten, **wie):
    unfertig = ordner / "unfertig"
    unfertig.unlink(missing_ok=True)
    try:
        with closing(sqlite3.connect(datei)) as quelle, closing(sqlite3.connect(unfertig)) as ziel:
            quelle.backup(ziel, **wie)
            pruefen(ziel, datei)
        fertig = ordner / f"{datei.stem}-{wiener_tag(jetzt())}.db"
        unfertig.replace(fertig)
    except BaseException:
        unfertig.unlink(missing_ok=True)  # läge sonst auf der vollen Platte
        raise
    for alt in sorted(ordner.glob(f"{datei.stem}-*.db"))[:-behalten]:
        alt.unlink()
    print(f"Gesichert: {fertig}")


def pruefen(db, datei):
    """Eine beschädigte Datenbank darf die guten Sicherungen nicht verdrängen und nicht ersetzen."""
    try:
        gut = db.execute("PRAGMA quick_check").fetchone()[0] == "ok"
    except sqlite3.DatabaseError:
        gut = False
    if not gut:
        sys.exit(f"{datei} ist beschädigt.")


def zurueckspielen(_, args):
    """Über SQLite statt durch Kopieren: So stört weder der laufende Dienst noch ein altes Journal."""
    art = args.datei.name.split("-")[0]
    if art not in ("anmeldung", "sync") or not args.datei.is_file():
        sys.exit("Bitte eine Datei wie sicherung/anmeldung-2027-01-30.db angeben.")
    ziel_datei = args.daten / f"{art}.db"
    with closing(sqlite3.connect(args.datei)) as quelle:
        pruefen(quelle, args.datei)
        try:
            with closing(sqlite3.connect(ziel_datei, timeout=10)) as ziel:
                quelle.backup(ziel)
        except sqlite3.DatabaseError as e:
            sys.exit(f"Nicht gelungen ({e}). Den Dienst anhalten, {ziel_datei} und "
                     f"{ziel_datei.name}-journal löschen, dann noch einmal.")  # fmt: skip
    anlegen(args.daten)  # die Sicherung kann von einer älteren Fassung sein
    konten.nachraeumen(args.daten, jetzt())
    berichte.nachraeumen(args.daten, jetzt())
    print(f"Zurückgespielt: {args.datei}")


def appdatei(db, args):
    """Schreibt nur die Datei auf die Ausgabe, damit man sie umleiten kann."""
    port = args.port
    if port is None:
        try:
            port = int(re.search(r"^PORT=(\d+)$", (EINSTELLUNGEN / "einstellungen").read_text(), re.M)[1])
        except (OSError, TypeError):
            sys.exit("Der Port des Dienstes ist nicht bekannt, bitte mit --port angeben.")
    try:
        pem = args.zertifikat.read_text().strip()
        ssl.PEM_cert_to_DER_cert(pem)  # ein Schlüssel oder etwas anderes scheitert hier
    except (OSError, ValueError):
        sys.exit(f"{args.zertifikat} ist kein lesbares Zertifikat.")
    print(json.dumps({"host": args.adresse, "port": port, "name": "orange-anmeldung", "cert": pem}, indent=1))


def _modell_ordner(args):
    o = args.daten / "modelle"
    o.mkdir(exist_ok=True)
    return o


def _konfig(args):
    try:
        return json.loads((_modell_ordner(args) / "konfig.json").read_text("utf-8"))
    except (OSError, ValueError):
        return {}


def _konfig_schreiben(args, konfig):
    (_modell_ordner(args) / "konfig.json").write_text(json.dumps(konfig, indent=1, ensure_ascii=False), "utf-8")


def _pro_konten(args):
    try:
        return set(json.loads((_modell_ordner(args) / "pro.json").read_text("utf-8")))
    except (OSError, ValueError):
        return set()


def modell_liste(_, args):
    ordner = _modell_ordner(args)
    konfig = _konfig(args)
    for p in sorted(ordner.glob("*.pt")):
        marke = " (Pro)" if konfig.get(p.stem, {}).get("pro") else ""
        print(f"{p.stem}{marke}  {p.stat().st_size // (1 << 20)} MB")
    pro = _pro_konten(args)
    if pro:
        print("Pro-Konten:", ", ".join(sorted(pro)))


def modell_hinzufuegen(_, args):
    name = args.name or args.datei.stem
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", name):
        sys.exit("Der Name darf nur Buchstaben, Ziffern, - und _ enthalten.")
    shutil.copyfile(args.datei, _modell_ordner(args) / f"{name}.pt")
    konfig = _konfig(args)
    konfig[name] = {"pro": bool(args.pro)}
    _konfig_schreiben(args, konfig)
    print(f"{name} hinzugefügt{' (Pro)' if args.pro else ''}")


def modell_entfernen(_, args):
    (_modell_ordner(args) / f"{args.name}.pt").unlink(missing_ok=True)
    konfig = _konfig(args)
    if konfig.pop(args.name, None) is not None:
        _konfig_schreiben(args, konfig)
    print(f"{args.name} entfernt")


def modell_pro(_, args):
    pro = _pro_konten(args)
    pro.discard(args.konto) if args.aufheben else pro.add(args.konto)
    (_modell_ordner(args) / "pro.json").write_text(json.dumps(sorted(pro)), "utf-8")
    print("Pro-Konten:", ", ".join(sorted(pro)) or "(keine)")


def befehle():
    p = argparse.ArgumentParser(prog="orange-admin", description="Verwaltung der Orange-Anmeldung")
    p.add_argument("--daten", type=Path, default=DATEN, help="Ordner der Datenbank")
    oben = p.add_subparsers(required=True, metavar="BEFEHL")

    def dazu(gruppe, wort, aktion, hilfe):
        b = gruppe.add_parser(wort, help=hilfe, description=hilfe)
        b.set_defaults(aktion=aktion)
        return b

    def mit_ablauf(b):
        wahl = b.add_mutually_exclusive_group(required=True)
        wahl.add_argument("--bis", type=datum, metavar="DATUM", help="letzter gültiger Tag")
        wahl.add_argument("--tage", type=zahl(0, MAX_TAGE), metavar="N", help="Tage ab heute")

    einladung = oben.add_parser("einladung", help="Einladungen").add_subparsers(
        required=True, metavar="BEFEHL"
    )
    b = dazu(einladung, "neu", einladung_neu, "Einladung anlegen und Code anzeigen")
    b.add_argument("name", type=name)
    mit_ablauf(b)
    b.add_argument("--geraete", type=zahl(1, 99), default=2, metavar="N", help="Vorgabe 2")
    dazu(einladung, "liste", einladung_liste, "alle Einladungen")
    b = dazu(einladung, "verlaengern", einladung_verlaengern, "Ablaufdatum hinausschieben")
    b.add_argument("name")
    mit_ablauf(b)
    b = dazu(einladung, "sperren", einladung_sperren, "Einladung sperren")
    b.add_argument("name")
    b.add_argument("--aufheben", action="store_true", help="Sperre zurücknehmen")

    geraete = oben.add_parser("geraete", help="Geräte eines Nutzers").add_subparsers(
        required=True, metavar="BEFEHL"
    )
    b = dazu(geraete, "liste", geraete_liste, "Geräte eines Nutzers")
    b.add_argument("name")
    b = dazu(geraete, "abmelden", geraete_abmelden, "ein Gerät oder alle abmelden")
    b.add_argument("name")
    wahl = b.add_mutually_exclusive_group(required=True)
    wahl.add_argument("geraet", nargs="?", help="Gerätename aus der Liste")
    wahl.add_argument("--alle", action="store_true")

    konto = oben.add_parser("konto", help="Nutzerkonten").add_subparsers(required=True, metavar="BEFEHL")
    dazu(konto, "liste", konto_liste, "alle Konten")
    for wort, aktion, hilfe in (
        ("info", konto_info, "ein Konto mit seinen Geräten"),
        ("sperren", konto_sperren, "Konto sperren (sperrt seine Einladung)"),
        ("passwort-ruecksetzen", konto_ruecksetzen, "neuer Wiederherstellungscode, alles andere ungültig"),
        ("loeschen", konto_loeschen, "Konto mit allen Daten endgültig löschen"),
    ):
        b = dazu(konto, wort, aktion, hilfe)
        b.add_argument("name")
        if aktion is konto_sperren:
            b.add_argument("--aufheben", action="store_true", help="Sperre zurücknehmen")

    geteilt = oben.add_parser("geteilt", help="geteilte Skins").add_subparsers(required=True, metavar="BEFEHL")
    dazu(geteilt, "liste", geteilt_liste, "alle geteilten Skins")
    dazu(geteilt, "loeschen", geteilt_loeschen, "einen löschen").add_argument("code")
    berichte.befehle(oben, dazu, zahl(1, 10**9), zeitpunkt)

    modell = oben.add_parser("modell", help="Modelle für weitergegebene Fassungen").add_subparsers(required=True, metavar="BEFEHL")
    dazu(modell, "liste", modell_liste, "alle Modelle auf dem Dienst")
    b = dazu(modell, "hinzufuegen", modell_hinzufuegen, "ein Modell ablegen (oder ersetzen)")
    b.add_argument("datei", type=Path, help="die .pt-Datei")
    b.add_argument("--name", help="Name ohne Endung; Vorgabe: der Dateiname")
    b.add_argument("--pro", action="store_true", help="nur für Pro-Konten")
    dazu(modell, "entfernen", modell_entfernen, "ein Modell löschen").add_argument("name")
    b = dazu(modell, "pro", modell_pro, "ein Konto als Pro führen oder das aufheben")
    b.add_argument("konto")
    b.add_argument("--aufheben", action="store_true")

    b = dazu(oben, "discord", discord, "Anmelden mit Discord einrichten oder abschalten")
    b.add_argument("was", choices=("einrichten", "aus"))
    b.add_argument("--datei", type=Path, default=EINSTELLUNGEN / "discord.json", help=argparse.SUPPRESS)
    b.add_argument("--gruppe", default="orange-anmeldung", help=argparse.SUPPRESS)

    b = dazu(oben, "version", versionen, "Versionen der App zeigen oder setzen")
    b.add_argument("was", nargs="?", choices=("neueste", "mindestens"))
    b.add_argument("version", nargs="?", type=version, metavar="X.Y.Z", help="oder „aus“")

    updates.befehle(oben, dazu)

    b = dazu(oben, "tagescode", tagescode, "heutigen Tagescode zeigen, an- oder abschalten")
    b.add_argument("was", nargs="?", choices=("zeigen", "an", "aus"), default="zeigen")
    dazu(oben, "uebersicht", uebersicht, "kurze Übersicht")
    b = dazu(oben, "appdatei", appdatei, "anmeldung.json für die App ausgeben")
    b.add_argument("adresse", help="unter der die App den Dienst erreicht")
    b.add_argument("--port", type=zahl(1, 65535), metavar="N", help="Vorgabe: der des Dienstes")
    b.add_argument("--zertifikat", type=Path, default=EINSTELLUNGEN / "zertifikat.pem")
    b = dazu(oben, "zurueckspielen", zurueckspielen, "eine Sicherung zurückspielen")
    b.add_argument("datei", type=Path)
    dazu(oben, "sichern", sichern, "Datenbank jetzt sichern (läuft sonst täglich von selbst)")
    return p


OHNE_DATENBANK = (sichern, zurueckspielen, discord, updates.einspielen,
                  modell_liste, modell_hinzufuegen, modell_entfernen, modell_pro)  # die ersten zwei öffnen sie selbst, discord ist root, Modelle sind nur Dateien

MIT_SYNC = (konto_liste, konto_info, geteilt_liste, berichte.liste, berichte.zeigen)  # lesen nur
NUR_SYNC = (geteilt_loeschen, berichte.loeschen)


def main(argv=None):
    os.umask(0o077)
    p = befehle()
    args = p.parse_args(argv)
    if args.aktion is versionen and bool(args.was) != bool(args.version):
        p.error("bitte „neueste“ oder „mindestens“ und dazu eine Version")
    if args.aktion is konto_loeschen and sys.stdin.isatty():
        if input(f"„{args.name}“ endgültig löschen? Den Namen noch einmal eingeben: ") != args.name:
            sys.exit("Nichts gelöscht.")
    if args.aktion is not discord:
        args.schluessel = anlegen(args.daten)
    if args.aktion in OHNE_DATENBANK:
        return args.aktion(None, args)
    # Erst speichern, dann zeigen: Eine stockende Ausgabe hielte sonst den ganzen Dienst an.
    aus = io.StringIO()
    if args.aktion in NUR_SYNC:
        offen = syncdatenbank(args.daten)
    elif args.aktion in MIT_SYNC:
        offen = datenbank(args.daten, lesen=True, sync=True)
    else:
        offen = datenbank(args.daten)
    args.danach = lambda: None
    with redirect_stdout(aus):
        with offen as db:
            args.aktion(db, args)
        args.danach()
    print(aus.getvalue(), end="")


if __name__ == "__main__":
    main()
