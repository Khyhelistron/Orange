"""Modelle für weitergegebene Fassungen: Der Dienst gibt ein Modell nur einem gültigen Konto.

Die Modelldateien legt der Besitzer unter `<daten>/modelle/<name>.pt` ab (server/README.md).
`<daten>/modelle/konfig.json` kann je Modell `{"pro": true}` setzen; dann bekommt es nur ein
Konto, dessen Name in `<daten>/modelle/pro.json` (einer Liste) steht. Ohne Eintrag ist ein
Modell für jedes gültige Konto da.

Jedes Konto lädt über seine eigene, abgesicherte Sitzung; der Dienst zählt die Geräte je Konto
(konten.py) und kann ein Konto sperren. So nützt ein weitergegebener Zugang nichts.
"""
import json
import re
from pathlib import Path

from ablage import Spaeter
from grund import Ablehnung

# Ein Modell kann bis 512 MB groß sein. Es wird nicht ganz in den Speicher gelesen, sondern in
# Stücken von 64 KB aus der Datei gelesen, während es schon unterwegs ist (wie updates.Stueck).
# Ein Stück ist zugleich die Grenze je Antwortschritt: Der Zeitgeber wird für jedes Stück neu
# gesetzt, nicht für die ganze Antwort.
STUECK = 64 * 1024

NAME = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
MAX = 512 * 1024 * 1024  # eine Modelldatei wiegt höchstens so viel
LANGSAMSTE = 32 * 1024  # Bytes je Sekunde, danach endet die Verbindung (wie bei updates.py)


def _ordner(v):
    return Path(v.dienst.daten) / "modelle"


def _konfig(v, name):
    try:
        roh = (_ordner(v) / "konfig.json").read_text("utf-8")
        return json.loads(roh).get(name, {})
    except (OSError, ValueError):
        return {}


def _pro_konten(v):
    try:
        return set(json.loads((_ordner(v) / "pro.json").read_text("utf-8")))
    except (OSError, ValueError):
        return set()


def liste(v):
    """Welche Modelle es gibt. Nur für ein gültiges Konto."""
    v.konto_lesen()
    namen = sorted(p.stem for p in _ordner(v).glob("*.pt")) if _ordner(v).is_dir() else []
    return {"models": namen}


def holen(v):
    """Gibt die Modelldatei als Rohbytes zurück, nur einem gültigen Konto (und, wo vermerkt, nur mit Pro)."""
    name = v.anfrage.get("name")
    if not isinstance(name, str) or not NAME.match(name):
        raise Ablehnung("bad_request")
    konto = v.konto_lesen()
    datei = _ordner(v) / f"{name}.pt"
    try:
        if not datei.is_file() or datei.stat().st_size > MAX:
            raise Ablehnung("not_found")
    except OSError:
        raise Ablehnung("not_found") from None
    if _konfig(v, name).get("pro") and konto["name"] not in _pro_konten(v):
        raise Ablehnung("pro_needed")
    # Große Antwort: nur ein Platz je Konto, und die Verbindung darf länger als GESAMTZEIT
    # offen bleiben (die Zeit gilt je Stück). Ohne das bricht ein 95-MB-Modell nach 20 Sekunden ab
    # und vier gleichzeitige Anfragen sprengen den Speicher des Dienstes (MemoryMax=300M).
    # Dazu ein eigenes Kontingent: 95 MB je Download, 10 in der Stunde und Konto sind 950 MB.
    v.dienst.modelle.nehmen(konto["id"])
    groesse = datei.stat().st_size
    if groesse > v.dienst.max_klein:
        v.grosser_platz(konto["id"])
        v.dienst.verlaengern(v.verbindung, groesse // LANGSAMSTE + 30)
    try:
        f = datei.open("rb")
    except OSError:
        raise Ablehnung("not_found") from None
    v.am_ende.append(f.close)  # eine ersetzte Datei bleibt lesbar, solange sie offen ist
    v.protokoll(f"modell/holen: {name} an {konto['name']}")
    ganze, rest = divmod(groesse, STUECK)
    return [Stueck(f, STUECK)] * ganze + [Stueck(f, rest)] * bool(rest)


class Stueck(Spaeter):
    """Ein Stück einer Modelldatei, erst beim Verschicken gelesen.

    Erbt von `ablage.Spaeter`, damit `dienst.senden` es beim Verschicken als Stück erkennt
    (`isinstance(stueck, ablage.Spaeter)`); `__init__` und `lesen` sind hier ersetzt."""

    def __init__(self, f, groesse):
        self.f, self.groesse = f, groesse

    def __len__(self):
        return self.groesse

    def lesen(self):
        stueck = self.f.read(self.groesse)
        if len(stueck) != self.groesse:
            raise OSError("Datei zu kurz")
        return stueck


WEGE = {"modell/holen": holen, "modell/liste": liste}
