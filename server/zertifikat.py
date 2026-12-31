"""Erzeugt Schlüssel und Zertifikat des Dienstes:  python3 zertifikat.py ORDNER

Zehn Jahre gültig, denn die App kennt genau dieses Zertifikat: Ein neues braucht eine neue App.
Es gilt schon ab 2020, damit auch PCs hineinkommen, deren Uhr nachgeht.
"""

import os
import secrets
import subprocess
import sys
import tempfile
import time
from pathlib import Path

NAME = "orange-anmeldung"
TAGE = 3650
BEGINN = "20200101000000Z"

# `openssl req` kann den Beginn erst ab 3.4 setzen, Ubuntu 24.04 hat 3.0. `openssl ca` kann es immer.
EINSTELLUNG = f"""
[ca]
default_ca = eigene
[eigene]
database = liste
serial = nummer
new_certs_dir = .
default_md = sha256
policy = alles
x509_extensions = zusatz
[alles]
commonName = supplied
[req]
distinguished_name = leer
[leer]
[zusatz]
subjectKeyIdentifier = hash
subjectAltName = DNS:{NAME}
basicConstraints = critical,CA:FALSE
"""


def erzeugen(ziel):
    """Legt `schluessel.pem` und `zertifikat.pem` in den Ordner `ziel`."""
    ende = time.strftime("%Y%m%d%H%M%SZ", time.gmtime(time.time() + TAGE * 86400))
    with tempfile.TemporaryDirectory() as ordner:
        ordner = Path(ordner)

        def openssl(*worte):
            subprocess.run(["openssl", *worte], cwd=ordner, check=True, capture_output=True)

        (ordner / "ca.cnf").write_text(EINSTELLUNG)
        (ordner / "liste").write_text("")
        (ordner / "nummer").write_text(f"{secrets.randbits(120) | 1 << 120:032X}\n")
        openssl(
            "req", "-new", "-config", "ca.cnf", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256",
            "-nodes", "-subj", f"/CN={NAME}", "-keyout", "schluessel.pem", "-out", "antrag.pem",
        )  # fmt: skip
        openssl(
            "ca", "-batch", "-notext", "-config", "ca.cnf", "-selfsign", "-keyfile", "schluessel.pem",
            "-in", "antrag.pem", "-out", "zertifikat.pem",
            "-startdate", BEGINN, "-enddate", ende,
        )  # fmt: skip
        # Erst der Schlüssel, dann das Zertifikat: Gibt es das Zertifikat, ist alles da.
        for datei, rechte in (("schluessel.pem", 0o600), ("zertifikat.pem", 0o644)):
            offen = os.open(Path(ziel, datei), os.O_WRONLY | os.O_CREAT | os.O_TRUNC, rechte)
            with open(offen, "wb") as f:
                f.write((ordner / datei).read_bytes())


if __name__ == "__main__":
    erzeugen(sys.argv[1])
