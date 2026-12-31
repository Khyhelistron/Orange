"""Der Dienst zum Ausprobieren auf diesem PC, mit Wegwerfdaten und einem nachgemachten Discord.

    python server/testdienst.py                 weiter mit den Daten vom letzten Mal
    python server/testdienst.py --frisch        alles leeren, die Einladungen sind wieder frei
    python server/testdienst.py --streng        mit den echten Bremsen
    python server/testdienst.py tagescode       nur den heutigen Tagescode zeigen
    python server/testdienst.py admin …         wie orange-admin, auf den Testdaten

Näheres in TESTDIENST.md. Nichts davon kommt auf den Server.
"""

import argparse
import base64
import hashlib
import json
import secrets
import shutil
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit

import dienst
import verwaltung
import zertifikat
from discord_tausch import WEITERLEITUNGEN, Discord
from grund import abdruck, anlegen, code_lesen, datenbank

ORDNER = Path(__file__).resolve().parent.parent / ".cache" / "tmp" / "testdienst"
PORT, DISCORD_PORT = 8453, 8454
EINLADUNGEN = {"Test A": "AAAA-CCCC-DDDD-EEEE", "Test B": "FFFF-GGGG-HHHH-JJJJ"}
CLIENT_ID, CLIENT_SECRET = "100000000000000001", "nur-zum-testen"
SCHLUESSEL = "11" * 32  # fest, damit der Tagescode auch nach --frisch derselbe ist


class FalschesDiscord(ThreadingHTTPServer):
    """Prüft wie das echte Client, Secret, Weiterleitung und PKCE; jeder Code gilt einmal.

    `nutzer` im Anmeldelink wählt, wer sich anmeldet (Vorgabe „orangenbaum“); „ablehnen“ bricht ab.
    """

    daemon_threads = True

    def __init__(self, port=0):
        super().__init__(("127.0.0.1", port), FalscheAnfrage)
        self.codes = {}  # Code -> (Nutzer, Weiterleitung, Abdruck des verifier)
        self.marken = {}  # Zugriffstoken -> Nutzer
        self.kaputt = None  # für Tests: Status, mit dem alles beantwortet wird
        self.adresse = f"http://127.0.0.1:{self.server_port}"
        self.api = f"{self.adresse}/api/v10"

    def neuer_code(self, nutzer, verifier, weiterleitung=WEITERLEITUNGEN[0]):
        """Was der Browser zurückbrächte."""
        pruefwert = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest())
        return self.ausstellen(nutzer, weiterleitung, pruefwert.rstrip(b"=").decode())

    def ausstellen(self, nutzer, weiterleitung, pruefwert):
        code = secrets.token_urlsafe(20)
        self.codes[code] = (nutzer, weiterleitung, pruefwert)
        return code


class FalscheAnfrage(BaseHTTPRequestHandler):
    def do_GET(self):
        ziel = urlsplit(self.path)
        if self.server.kaputt:
            return self.senden(self.server.kaputt, {"message": "kaputt"})
        if ziel.path in ("/oauth2/authorize", "/api/oauth2/authorize", "/api/v10/oauth2/authorize"):
            return self.anmeldeseite({k: w[0] for k, w in parse_qs(ziel.query).items()})
        nutzer = self.server.marken.get(self.headers.get("Authorization", "").removeprefix("Bearer "))
        if ziel.path != "/api/v10/users/@me" or not nutzer:
            return self.senden(401, {"message": "401: Unauthorized"})
        nummer = str(int.from_bytes(hashlib.sha256(nutzer.encode()).digest()[:7]) + 10**17)
        self.senden(200, {"id": nummer, "username": nutzer, "global_name": nutzer.title()})

    def anmeldeseite(self, f):
        fehlt = [
            name
            for name, stimmt in (
                ("client_id", f.get("client_id") == CLIENT_ID),
                ("response_type", f.get("response_type") == "code"),
                ("scope", f.get("scope") == "identify"),
                ("redirect_uri", f.get("redirect_uri") in WEITERLEITUNGEN),
                ("code_challenge_method", f.get("code_challenge_method") == "S256"),
                ("code_challenge", len(f.get("code_challenge", "")) == 43),
                ("state", bool(f.get("state"))),
            )
            if not stimmt
        ]
        if fehlt:
            return self.senden(400, {"falsch": fehlt})
        nutzer = f.get("nutzer", "orangenbaum")
        if nutzer == "ablehnen":
            antwort = {"error": "access_denied"}
        else:
            antwort = {"code": self.server.ausstellen(nutzer, f["redirect_uri"], f["code_challenge"])}
        self.send_response(302)
        self.send_header("Location", f"{f['redirect_uri']}?{urlencode(antwort | {'state': f['state']})}")
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_POST(self):
        text = self.rfile.read(int(self.headers.get("Content-Length", 0))).decode()
        f = {k: w[0] for k, w in parse_qs(text).items()}
        if self.server.kaputt:
            return self.senden(self.server.kaputt, {"message": "kaputt"})
        if (f.get("client_id"), f.get("client_secret")) != (CLIENT_ID, CLIENT_SECRET):
            return self.senden(401, {"error": "invalid_client"})
        if self.path == "/api/v10/oauth2/token/revoke":
            self.server.marken.pop(f.get("token"), None)
            return self.senden(200, {})
        nutzer, weiterleitung, pruefwert = self.server.codes.pop(f.get("code"), (None, None, None))
        verifier = hashlib.sha256(f.get("code_verifier", "").encode()).digest()
        passt = base64.urlsafe_b64encode(verifier).rstrip(b"=").decode() == pruefwert
        if self.path != "/api/v10/oauth2/token" or not passt or f.get("redirect_uri") != weiterleitung:
            return self.senden(400, {"error": "invalid_grant"})
        marke = secrets.token_urlsafe(20)
        self.server.marken[marke] = nutzer
        self.senden(200, {"access_token": marke, "token_type": "Bearer", "scope": "identify"})

    def senden(self, status, antwort):
        koerper = json.dumps(antwort).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(koerper)))
        self.end_headers()
        self.wfile.write(koerper)

    def log_message(self, *_):
        pass


def vorbereiten(ordner, frisch):
    daten = ordner / "daten"
    if frisch and daten.exists():
        shutil.rmtree(daten)
    daten.mkdir(parents=True, exist_ok=True)
    # Das Zertifikat bleibt auch bei --frisch, sonst passte die anmeldung.json der App nicht mehr.
    if not (ordner / "zertifikat.pem").exists():
        zertifikat.erzeugen(ordner)
    if not (daten / "tagesschluessel").exists():
        (daten / "tagesschluessel").write_text(SCHLUESSEL)
    (ordner / "discord.json").write_text(
        json.dumps({"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET})
    )
    pem = (ordner / "zertifikat.pem").read_text().strip()
    app = {"host": "127.0.0.1", "port": PORT, "name": zertifikat.NAME, "cert": pem}
    (ordner / "anmeldung.json").write_text(json.dumps(app, indent=1))
    anlegen(daten)
    with datenbank(daten) as db:
        for name, code in EINLADUNGEN.items():
            db.execute(
                "INSERT OR IGNORE INTO einladung (name, code_abdruck, gueltig_bis, max_geraete)"
                " VALUES (?, ?, ?, 5)",
                [name, abdruck(code_lesen(code)), int(dienst.uhr()) + 365 * 86400],
            )
    return daten


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    if sys.argv[1:2] == ["admin"]:
        return verwaltung.main(["--daten", str(ORDNER / "daten"), *sys.argv[2:]])
    p = argparse.ArgumentParser(description="Testdienst für Orange")
    p.add_argument("was", nargs="?", choices=["tagescode"])
    p.add_argument("--frisch", action="store_true", help="mit leeren Daten beginnen")
    p.add_argument("--streng", action="store_true", help="mit den echten Bremsen")
    args = p.parse_args()
    if args.was:
        return verwaltung.main(["--daten", str(ORDNER / "daten"), "tagescode"])

    discord = FalschesDiscord(DISCORD_PORT)
    daten = vorbereiten(ORDNER, args.frisch)
    threading.Thread(target=discord.serve_forever, daemon=True).start()
    server = dienst.Dienst(
        "127.0.0.1",
        PORT,
        daten,
        ORDNER / "zertifikat.pem",
        ORDNER / "schluessel.pem",
        Discord(ORDNER / "discord.json", discord.api),
    )
    if not args.streng:
        for bremse in vars(server).values():
            if isinstance(bremse, dienst.Bremse):
                bremse.anzahl *= 50
            if isinstance(bremse, dienst.Verzoegerung):
                bremse.frei *= 50
    print(f"Testdienst läuft: https://127.0.0.1:{PORT}, Discord {discord.adresse}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
