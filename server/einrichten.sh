#!/bin/bash
# Richtet den Orange-Anmeldedienst auf Ubuntu 24.04 ein, aktualisiert oder entfernt ihn.
#
#   sudo bash einrichten.sh                         einrichten oder aktualisieren
#   sudo bash einrichten.sh --port 9443             ebenso, mit anderem Port
#   sudo bash einrichten.sh entfernen               entfernen, Daten und Zertifikat behalten
#   sudo bash einrichten.sh entfernen --mit-daten   alles entfernen
set -euo pipefail

NAME=orange-anmeldung
PROGRAMM=/opt/$NAME
EINSTELLUNGEN=/etc/$NAME
DATEN=/var/lib/$NAME
UNITS=/etc/systemd/system
QUELLE=$(dirname "$(readlink -f "$0")")
DATEIEN=(dienst.py grund.py konten.py ablage.py berichte.py updates.py modelle.py discord_tausch.py verwaltung.py zertifikat.py)

abbruch() { echo "$*" >&2; exit 1; }

entfernen() {
    systemctl disable --now $NAME.service orange-sicherung.timer 2>/dev/null || true
    rm -f $UNITS/$NAME.service $UNITS/orange-sicherung.service $UNITS/orange-sicherung.timer
    systemctl daemon-reload
    rm -rf $PROGRAMM $PROGRAMM.alt /usr/local/bin/orange-admin
    if [ "${1:-}" = --mit-daten ]; then
        rm -rf $DATEN $EINSTELLUNGEN
        if id $NAME >/dev/null 2>&1; then userdel $NAME; fi
        echo "Dienst, Daten und Zertifikat entfernt."
    else
        echo "Dienst entfernt. Geblieben sind $DATEN und $EINSTELLUNGEN."
    fi
}

zertifikat() {
    # Nur beim ersten Mal: Die App kennt genau dieses, ein neues Zertifikat braucht eine neue App.
    [ -e $EINSTELLUNGEN/zertifikat.pem ] || python3 -B $PROGRAMM/zertifikat.py $EINSTELLUNGEN \
        || abbruch "Kein Zertifikat erzeugt."
    # Jedes Mal, falls ein früherer Lauf davor abgebrochen ist.
    chown root:$NAME $EINSTELLUNGEN/schluessel.pem
    chmod 640 $EINSTELLUNGEN/schluessel.pem
    chmod 644 $EINSTELLUNGEN/zertifikat.pem
}

antwortet() {
    python3 - "$1" <<'PY'
import ssl, sys, time, urllib.request
ohne_pruefung = ssl._create_unverified_context()  # nur zu sich selbst
for _ in range(20):
    try:
        url = f"https://127.0.0.1:{sys.argv[1]}/v1/health"
        sys.exit(urllib.request.urlopen(url, timeout=3, context=ohne_pruefung).status != 200)
    except OSError:
        time.sleep(0.5)
sys.exit(1)
PY
}

zuruecktauschen() {
    mv $PROGRAMM.alt/$NAME.service $UNITS/
    rm -rf $PROGRAMM
    mv $PROGRAMM.alt $PROGRAMM
    systemctl daemon-reload
    systemctl restart $NAME.service || true
    echo "Die bisherige Fassung läuft wieder." >&2
}

einrichten() {
    local port=$1
    command -v openssl >/dev/null || abbruch "openssl fehlt: apt install openssl"
    python3 -c 'import sys; sys.exit(sys.version_info < (3, 12))' || abbruch "Python 3.12 oder neuer fehlt."
    python3 -c 'import zoneinfo; zoneinfo.ZoneInfo("Europe/Vienna")' 2>/dev/null \
        || abbruch "Zeitzonen fehlen: apt install tzdata"

    # Lädt alle Teile, bevor etwas ersetzt wird.
    python3 -B "$QUELLE/verwaltung.py" --help >/dev/null || abbruch "Die neuen Dateien laufen hier nicht."

    id $NAME >/dev/null 2>&1 || useradd --system --user-group --no-create-home --shell /usr/sbin/nologin $NAME
    install -d -m 755 $PROGRAMM $EINSTELLUNGEN
    install -d -m 700 -o $NAME -g $NAME $DATEN
    rm -rf $PROGRAMM.alt
    if [ -e $PROGRAMM/dienst.py ] && [ -e $UNITS/$NAME.service ]; then
        cp -a $PROGRAMM $PROGRAMM.alt
        cp $UNITS/$NAME.service $PROGRAMM.alt/
    fi
    for datei in "${DATEIEN[@]}"; do install -m 644 "$QUELLE/$datei" $PROGRAMM/; done
    install -m 644 "$QUELLE/$NAME.service" $UNITS/
    zertifikat

    # Ohne --port bleibt bei einer Aktualisierung der bisherige.
    if [ -z "$port" ] && [ -e $EINSTELLUNGEN/einstellungen ]; then
        port=$(sed -n 's/^PORT=//p' $EINSTELLUNGEN/einstellungen)
    fi
    port=${port:-8443}
    echo "PORT=$port" >$EINSTELLUNGEN/einstellungen

    cat >/usr/local/bin/orange-admin <<EOT
#!/bin/sh
# Läuft als Nutzer des Dienstes, damit ihm die Datenbank weiter gehört.
[ "\$(id -u)" = 0 ] || exec sudo "\$0" "\$@"
# Nur die Discord-Einstellungen gehören root: Der Dienst darf sie lesen, aber nicht ändern.
[ "\${1:-}" != discord ] || exec /usr/bin/python3 -B $PROGRAMM/verwaltung.py "\$@"
exec runuser -u $NAME -- /usr/bin/python3 -B $PROGRAMM/verwaltung.py "\$@"
EOT
    chmod 755 /usr/local/bin/orange-admin

    cat >$UNITS/orange-sicherung.service <<EOT
[Unit]
Description=Orange Anmeldedienst: Datenbank sichern

[Service]
Type=oneshot
User=$NAME
Group=$NAME
ExecStart=/usr/bin/python3 $PROGRAMM/verwaltung.py sichern
StateDirectory=$NAME
StateDirectoryMode=0700
UMask=0077
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
PrivateNetwork=yes
NoNewPrivileges=yes
CapabilityBoundingSet=
EOT
    cat >$UNITS/orange-sicherung.timer <<EOT
[Unit]
Description=Orange Anmeldedienst: täglich sichern

[Timer]
OnCalendar=*-*-* 03:30:00
Persistent=true

[Install]
WantedBy=timers.target
EOT

    systemctl daemon-reload
    systemctl enable --quiet $NAME.service orange-sicherung.timer
    systemctl restart $NAME.service orange-sicherung.timer
    if ! antwortet "$port"; then
        if [ -d $PROGRAMM.alt ]; then zuruecktauschen; fi
        abbruch "Der Dienst antwortet nicht. Ursache: journalctl -u $NAME -n 60"
    fi
    rm -rf $PROGRAMM.alt

    echo "Der Anmeldedienst läuft auf Port $port."
    echo "Fingerabdruck des Zertifikats (SHA-256) für die App:"
    openssl x509 -in $EINSTELLUNGEN/zertifikat.pem -noout -fingerprint -sha256 \
        | cut -d= -f2 | tr -d : | tr A-F a-f
    if command -v ufw >/dev/null && ufw status | grep -q "^Status: active"; then
        echo "Die Firewall ist an. Port öffnen: sudo ufw allow $port/tcp"
    fi
    firewall "$port"
}

# Gegen den Angriff von außen, den der Dienst allein nicht abwehren kann (B12): Jede Adresse
# bekommt nur sechs neue Verbindungen in 30 Sekunden. Das bremst den Sturm auf den TLS-Handshake
# und das Belegen der 200 Plätze. Die Regeln des Dienstes (4 gleichzeitig, 60 Anfragen je Minute)
# bleiben unberührt. `ufw limit` ist ein `allow` mit Zählung: mehr als sechs in 30 Sekunden werden
# verworfen, nicht dauerhaft gesperrt.
firewall() {
    local port=$1
    ufw limit "$port/tcp" comment "Orange-Anmeldung: 6 neue Verbindungen je 30 s und Adresse" >/dev/null
    echo "Firewall: $port/tcp auf 6 neue Verbindungen je 30 s und Adresse begrenzt."
}

[ "$(id -u)" = 0 ] || abbruch "Bitte mit sudo starten."
case "${1:-}" in
    "") einrichten "" ;;
    --port)
        [[ "${2:-}" =~ ^[0-9]{4,5}$ ]] && ((10#$2 >= 1024 && 10#$2 <= 65535)) \
            || abbruch "Der Port muss zwischen 1024 und 65535 liegen."
        einrichten "$2" ;;
    entfernen)
        [[ "${2:-}" =~ ^(--mit-daten)?$ ]] || abbruch "Unbekannt: $2"
        entfernen "${2:-}" ;;
    *) abbruch "Aufruf: einrichten.sh [--port N] | entfernen [--mit-daten]" ;;
esac
