"""Fragt Discord, wer sich da anmeldet: OAuth2 mit PKCE, nur `identify`."""

import json
import re
import ssl
import threading
import urllib.error
import urllib.request
from http.client import HTTPException
from urllib.parse import urlencode, urlsplit

from grund import Ablehnung, feld

API = "https://discord.com/api/v10"
WEITERLEITUNGEN = [f"http://127.0.0.1:{port}/discord" for port in (47821, 47822, 47823)]
ZUGLEICH = 4
GEDULD = 5  # Sekunden je Schritt
MAX_ANTWORT = 65536
CODE = re.compile(r"[\x21-\x7e]{1,512}")
VERIFIER = re.compile(r"[A-Za-z0-9._~-]{43,128}")


class NieWeiter(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


def api_pruefen(adresse):
    """Das Secret geht nur an Discord oder, in Tests, an diesen Rechner."""
    teile = urlsplit(adresse)
    if teile.scheme == "https" or (teile.scheme == "http" and teile.hostname == "127.0.0.1"):
        return adresse.rstrip("/")
    raise ValueError("nur https oder http://127.0.0.1")


class Discord:
    def __init__(self, datei, api=API):
        self.datei = datei
        self.api = api_pruefen(api)
        self.plaetze = threading.BoundedSemaphore(ZUGLEICH)
        self.netz = urllib.request.build_opener(
            urllib.request.ProxyHandler({}),
            urllib.request.HTTPSHandler(context=ssl.create_default_context()),
            NieWeiter(),
        )

    def einrichtung(self):
        """Jedes Mal neu gelesen: Einrichten und Abschalten wirken ohne Neustart."""
        try:
            daten = json.loads(self.datei.read_text())
            return {"client_id": str(daten["client_id"]), "client_secret": str(daten["client_secret"])}
        except (OSError, ValueError, KeyError, TypeError):
            return None

    def client_id(self):
        einrichtung = self.einrichtung()
        return einrichtung and einrichtung["client_id"]

    def wer(self, anfrage):
        """Tauscht den Code ein und liefert (Discord-Nummer, Anzeigename)."""
        code, verifier = feld(anfrage, "code"), feld(anfrage, "verifier")
        weiterleitung = feld(anfrage, "redirect")
        if (
            weiterleitung not in WEITERLEITUNGEN
            or not CODE.fullmatch(code)
            or not VERIFIER.fullmatch(verifier)
        ):
            raise Ablehnung("bad_request")
        zugang = self.einrichtung()
        if not zugang:
            raise Ablehnung("discord_off")
        if not self.plaetze.acquire(blocking=False):
            raise Ablehnung("slow_down", GEDULD)
        try:
            marke = self.fragen(
                "/oauth2/token",
                zugang
                | {
                    "grant_type": "authorization_code",
                    "code": code,
                    "redirect_uri": weiterleitung,
                    "code_verifier": verifier,
                },
            )["access_token"]
            try:
                return nutzer(self.fragen("/users/@me", marke=marke))
            finally:
                # Gebraucht wurde er nur für diese eine Frage.
                try:
                    self.fragen("/oauth2/token/revoke", zugang | {"token": marke})
                except (OSError, HTTPException, ValueError):
                    pass
        except (OSError, HTTPException, ValueError, KeyError, TypeError):
            raise Ablehnung("discord_failed") from None
        finally:
            self.plaetze.release()

    def fragen(self, weg, felder=None, marke=None):
        anfrage = urllib.request.Request(
            self.api + weg, urlencode(felder).encode() if felder else None, {"User-Agent": "DiscordBot (Orange, 2)"}
        )
        if marke:
            anfrage.add_header("Authorization", f"Bearer {marke}")
        try:
            with self.netz.open(anfrage, timeout=GEDULD) as antwort:
                return json.loads(antwort.read(MAX_ANTWORT) or b"{}")
        except urllib.error.HTTPError as e:
            e.close()
            raise


def nutzer(daten):
    nummer = daten["id"]
    if not isinstance(nummer, str) or not re.fullmatch(r"[0-9]{1,20}", nummer):
        raise ValueError
    name = daten.get("global_name") or daten.get("username") or ""
    name = "".join(z for z in str(name)[:64] if z.isprintable()).strip()
    return nummer, name[:32] or "Discord"
