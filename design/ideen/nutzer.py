"""Rechnet jede Idee aus nutzer.md einmal mit den echten Aufzeichnungen durch (nur lesen, nur Standardbibliothek).
Aufruf: python nutzer.py   Dauer: etwa 10 Sekunden"""
import datetime as dt, json, math, random, statistics as st
from collections import Counter, defaultdict
from pathlib import Path

DATEN = Path(__file__).resolve().parents[2] / "testdaten"
FULL, KING = 3052, 4824                      # Leben der Türme auf Level 11, so stehen sie in den Aufzeichnungen
PRINZESS = ("own_left", "own_right", "enemy_left", "enemy_right")
med = st.median


def ergebnis(r):
    a, b = r["crowns_own"], r["crowns_enemy"]
    return "S" if a > b else "N" if b > a else "U"


def lade():
    """Matches mit Datum (wie matches.rs: von hinten nach vorn) und dem passenden Stück aus trace.jsonl."""
    rows = [json.loads(z) for z in open(DATEN / "matches.jsonl", encoding="utf-8") if z.strip()]
    tag, davor = dt.date(2026, 12, 12), None
    for r in reversed(rows):
        if r.get("date"):
            tag = dt.date.fromisoformat(r["date"])
        elif davor and r["t"] > davor:
            tag -= dt.timedelta(1)
        davor, r["date"] = r["t"], tag.isoformat()
        r["ende"] = dt.datetime.fromisoformat(f"{r['date']} {r['t']}").timestamp()
        r["erg"] = ergebnis(r)
    stuecke, vor = [], None
    for z in open(DATEN / "trace.jsonl", encoding="utf-8"):
        x = json.loads(z)
        if vor is None or x["tick"] + 200 < vor["tick"] or x["t"] - vor["t"] > 60:
            stuecke.append([])
        stuecke[-1].append(x)
        vor = x
    for r in rows:
        nah = [s for s in stuecke if -3 <= r["ende"] - s[-1]["t"] <= 25 and s[-1]["tick"] > 200]
        r["spur"] = min(nah, key=lambda s: abs(r["ende"] - s[-1]["t"])) if nah else []
    return rows


def kopf(n, titel):
    print(f"\n[{n}] {titel}")


def zahl(rows):
    c = Counter(r["erg"] for r in rows)
    return f"{len(rows)} Matches: {c['S']} Siege, {c['N']} Niederlagen, {c['U']} Unentschieden"


def zuege(r):
    """Gespielte Karten: Sekunde, Karte, Feld, und ob die Karte in den 3 Sekunden danach aus der Hand verschwand."""
    s = r["spur"]
    for i, x in enumerate(s):
        for a in x["actions"]:
            karte = x["hand_names"][a["slot"]]
            danach = [y for y in s[i + 1:i + 60] if y["t"] - x["t"] <= 3]
            weg = bool(danach) and sum(karte not in y["hand_names"] for y in danach) * 3 >= len(danach)
            yield x["tick"] / 20, karte, a["tile"], weg


def tuerme(r):
    """Leben der vier Türme über die Zeit. Leben steigt nie; Mitte aus 5 Werten; die ersten 20 s werden oft falsch gelesen."""
    stand, puffer = dict.fromkeys(PRINZESS, FULL), defaultdict(list)
    for x in r["spur"]:
        if x["tick"] >= 400:
            for k in PRINZESS:
                if k in x["towers"]:
                    puffer[k] = (puffer[k] + [x["towers"][k]])[-5:]
                    stand[k] = min(stand[k], st.median_high(puffer[k]))
            yield x["tick"] / 20, dict(stand)


def stille(r):
    """Sekunden zwischen der letzten gespielten Karte und dem Ende."""
    s = r["spur"]
    return s[-1]["t"] - max((x["t"] for x in s if x["actions"]), default=s[0]["t"])


rows = lade()
M = [r for r in rows if r["ticks"] >= 1200]              # dieselbe Grenze wie MIN_TICKS in matches.rs
T = [r for r in M if r["spur"]]
print(f"{len(rows)} Zeilen, davon zählt die App {zahl(M)}; mit Verlauf {len(T)}")
nacht = [r for r in M if "2026-12-11 17:41" <= f"{r['date']} {r['t']}" <= "2026-12-12 13:43"]

kopf(1, "Siege bleiben")
abend = [r for r in M if r["date"] == "2026-12-11" and r["t"] >= "17:41"]
tempo = len(abend) / ((abend[-1]["ende"] - abend[0]["ende"]) / 3600)
print(f"{tempo:.1f} Matches je Stunde, 30 Aufnahmen reichen {30 / tempo:.1f} Stunden zurück")
print(f"11.12. 17:41 bis 12.12. 13:43: {zahl(nacht)}; unter den letzten 30 noch {sum(r['erg'] == 'S' for r in nacht[-30:])} Siege")
bilder = med(r["frames"] / 4 + r["plays"] for r in T if r["date"] == "2026-12-12")
print(f"{bilder:.0f} Bilder je Match (Median 12.12.) x 139 KB = {bilder * 0.139:.0f} MB")

kopf(2, "Echtes Ergebnis")
frueh = [r for r in M if r["ticks"] < 3500]
print(f"vor 2:55 zu Ende: {len(frueh)}, davon mit 3 Kronen gespeichert: {sum(max(r['crowns_own'], r['crowns_enemy']) == 3 for r in frueh)}, als Unentschieden: {sum(r['erg'] == 'U' for r in frueh)}")
print(f"Leben des gegnerischen Königsturms je gelesen: {sum('enemy_king' in x['towers'] for r in T for x in r['spur'])} von {sum(len(r['spur']) for r in T)} Bildern")
ganz = []
for r in rows:
    r = dict(r, teile=1)
    if ganz and r["ticks"] and ganz[-1]["ticks"] and -5 < (luecke := r["ende"] - r["ticks"] / 20 - ganz[-1]["ende"]) < 7:
        a = ganz.pop()
        r.update(ticks=a["ticks"] + luecke * 20 + r["ticks"], teile=a["teile"] + 1, crowns_own=max(a["crowns_own"], r["crowns_own"]), crowns_enemy=max(a["crowns_enemy"], r["crowns_enemy"]))
        r["tower_hp"] = {k: min(h.get(k, 9999) for h in (a["tower_hp"], r["tower_hp"])) for k in a["tower_hp"] | r["tower_hp"]}
    ganz.append(r)


def regel(r):
    hp, e = r["tower_hp"], ergebnis(r)
    if r["ticks"] < 3500:                                # nur ein gefallener König beendet das Spiel vor 3:00
        return "N 3" if e == "N" or e == "U" and hp.get("own_king", KING) < KING * 0.95 else "S 3" if e == "S" else "unklar"
    if e == "U" and r["ticks"] >= 5900:                  # Stechen: der schwächste Turm verliert
        a, b = (min(hp.get(f"{s}_{k}", 9999) for k in ("left", "right")) for s in ("own", "enemy"))
        return "S" if a > b else "N"
    return "unklar" if e == "U" else e


G = [r for r in ganz if r["ticks"] >= 1200]
print(f"in Stücke zerlegt: {sum(r['teile'] > 1 for r in ganz)} Matches; danach {len(G)} Matches")
print("nach den Regeln:", dict(Counter(map(regel, G))))
abstand = sorted(b["ende"] - a["ende"] for a, b in zip(G, G[1:]))
print(f"kleinster Abstand zweier Matches {abstand[0]:.0f} s; 25 Kämpfe der API sind {25 / tempo:.1f} Stunden")

kopf(3, "Seit du weg warst, mit Match zum Ansehen")
print("weg von 11.12. 17:41 bis 12.12. 13:43:", zahl(nacht), f"; gespielt {sum(r['ticks'] for r in nacht) / 72000:.1f} h")
for r in (r for r in T if r["erg"] == "S"):
    v = list(tuerme(r))
    rueck, wann = max((b["enemy_left"] + b["enemy_right"] - b["own_left"] - b["own_right"], s) for s, b in v)
    faellt = max((next(s for s, b in v if b[k] == 0) for k in PRINZESS[2:] if v[-1][1][k] == 0), default=0)
    schwach = min(v[-1][1][k] for k in PRINZESS[:2])
    art = "Rückstand" if rueck >= 1000 else "letzte Sekunde" if faellt >= 160 and r["ticks"] >= 3400 else "knapp" if schwach <= 400 else "-"
    r["wert"] = rueck
    print(f"  {r['date'][8:]}.12. {r['t'][:5]} {r['crowns_own']}:{r['crowns_enemy']}  Rückstand {max(rueck, 0):4d} bei {int(wann) // 60}:{int(wann) % 60:02d}, letzter Turm {int(faellt) // 60}:{int(faellt) % 60:02d}, eigener schwächster Turm {schwach:4d}  {art}")
beste = max((r for r in nacht if r["erg"] == "S"), key=lambda r: r["wert"])
print(f"Auswahl für diese Zeit: {beste['date']} {beste['t']}")

kopf(4, "Karten auf der Kurve")
Z = {r["ende"]: list(zuege(r)) for r in T}
alle = [z for v in Z.values() for z in v]
for tag in ("2026-12-10", "2026-12-11", "2026-12-12"):
    v = [z for r in T if r["date"] == tag for z in Z[r["ende"]]]
    print(f"  {tag}: {len(v)} Karten, bestätigt {sum(z[3] for z in v) / len(v):.0%}")
eng = [b[0] - a[0] for v in Z.values() for a, b in zip(v, v[1:])]
print(f"{len(alle)} Karten, Name unbekannt {sum(z[1] is None for z in alle)}; je Match Median {med(map(len, Z.values())):.0f}, höchstens {max(map(len, Z.values()))}; weniger als 3 s zur nächsten: {sum(e < 3 for e in eng) / len(eng):.0%}")

kopf(5, "Falsches Deck")
d = [(r["deck_cards_seen"], r["ticks"]) for r in rows if "deck_cards_seen" in r]
print("deck_cards_seen ab 60 s Spielzeit:", dict(Counter(n for n, t in d if t >= 1200)), "; Bruchstücke:", [x for x in d if x[1] < 1000])

kopf(6, "Alle Matches eines Tages")
v = M[-40:]
print(f"die letzten 40 reichen bis {v[0]['date']} {v[0]['t'][:5]}; erreichbar {40 / len(M):.0%} der Matches, {sum(r['erg'] == 'S' for r in v)} von {sum(r['erg'] == 'S' for r in M)} Siegen; Matches je Tag {dict(Counter(r['date'][8:] for r in M))}")

kopf(7, "Orange merkt, wenn etwas nicht stimmt")
alarm = []
for i in range(5, len(T) + 1):
    w = T[i - 5:i]
    alarm.append((w[-1]["date"][8:], w[-1]["t"], sum(stille(r) >= 30 for r in w), med(r["frames"] * 20 / r["ticks"] for r in w)))
still = [a for a in alarm if a[2] >= 3]
langsam = [a[3] < 2 for a in alarm]
print(f"Stille (3 von 5 Matches enden mit 30 s ohne Karte): {len(still)} von {len(alarm)} Stellen, zuerst {still[0][0]}.12. {still[0][1]}, davor nie")
print(f"zu langsam (Median der letzten 5 unter 2 Bildern je s): {sum(langsam)} von {len(alarm)} Stellen in {sum(b and not a for a, b in zip([False] + langsam, langsam))} Phasen")
for tag in ("2026-12-10", "2026-12-11", "2026-12-12"):
    print(f"  {tag}: {med(r['frames'] * 20 / r['ticks'] for r in T if r['date'] == tag):.1f} Bilder je s")
for name, v in (("unter 2", [r for r in T if r["frames"] * 20 / r["ticks"] < 2]), ("ab 2", [r for r in T if r["frames"] * 20 / r["ticks"] >= 2])):
    print(f"  {name} Bilder je s: {zahl(v)}")
ok, fehl = (sum(r.get(k) or 0 for r in M) for k in ("tap_ok", "tap_fail"))
print(f"Tipps: {ok} angekommen, {fehl} nicht ({fehl / (ok + fehl):.2%})")

kopf(8, "Warum der Bot stillstand")
for a, b in zip(M, M[1:]):
    if a["date"] == b["date"] and b["ende"] - a["ende"] > 1080:            # dieselbe Grenze wie in Start.tsx
        print(f"  {a['date'][8:]}.12. {a['t'][:5]} bis {b['t'][:5]}: {(b['ende'] - a['ende']) / 60:.0f} min, Grund nirgends gespeichert")

kopf(9, "Jetzt zuschauen")
treffer = Counter()
for r in T:
    for x in r["spur"]:
        s, w = x["tick"] / 20, x["towers"]
        steht = {q: [w.get(f"{q}_{k}", FULL) for k in ("left", "right")] for q in ("own", "enemy")}
        gleich = steht["own"].count(0) == steht["enemy"].count(0)
        if s >= 182 or s >= 120 and gleich and all(min([h for h in v if h] or [9999]) <= 800 for v in steht.values()):
            treffer["Verlängerung" if s >= 182 else "eng vor Schluss"] += 1
            break
n = sum(treffer.values())
print(f"{n} von {len(T)} Matches ({n / len(T):.1%}) {dict(treffer)}: alle {60 / (tempo * n / len(T)):.0f} Minuten eins")

kopf(10, "Zeitraffer")
v = sorted(r["frames"] / 4 + r["plays"] for r in T if r["date"] == "2026-12-12")
print(f"Bilder je Match am 12.12.: Median {med(v):.0f} (Viertel {v[len(v) // 4]:.0f} bis {v[3 * len(v) // 4]:.0f}); bei 10 je s {med(v) / 10:.0f} s Film, bei 48 KB je Bild {med(v) * 0.048:.0f} MB")

kopf(11, "Handschrift")
F = defaultdict(Counter)
for s, karte, feld, weg in alle:
    if feld and weg:
        F[karte.replace("Evo", "")][tuple(feld)] += 1
for k, c in sorted(F.items(), key=lambda x: -sum(x[1].values())):
    n = sum(c.values())
    feld, m = c.most_common(1)[0]
    print(f"  {k:10s} {n:4d}-mal auf {len(c):3d} Feldern, häufigstes {feld} {m / n:.0%}, rechts (x>9) {sum(v for (x, y), v in c.items() if x > 9) / n:.0%}")
print("erster Turm des Gegners:", dict(Counter(next((k for x in r["spur"] for k in PRINZESS[2:] if x["towers"].get(k) == 0), "keiner") for r in T)))

kopf(12, "Duell")
zufall = random.Random(1)


def besser(s1, n1, s2, n2, k=20000):
    """Wahrscheinlichkeit, dass der zweite wirklich öfter gewinnt."""
    return sum(zufall.betavariate(1 + s2, 1 + n2 - s2) > zufall.betavariate(1 + s1, 1 + n1 - s1) for _ in range(k)) / k


J = {t: (sum(r["erg"] == "S" for r in M if r["date"] == t), sum(r["date"] == t for r in M)) for t in sorted({r["date"] for r in M})}
a, b, c = J.values()
print("Siege, Matches je Tag:", J)
print(f"12. besser als 10.: {besser(*a, *c):.1%}; 12. besser als 11.: {besser(*b, *c):.1%}")


def duell(pa, pb, grenze=0.995, erst=30, dazu=10, hoechstens=200):
    sa = sb = n = 0
    while n < hoechstens:
        k = dazu if n else erst
        sa += sum(zufall.random() < pa for _ in range(k)); sb += sum(zufall.random() < pb for _ in range(k)); n += k
        p, q = (sa + 1) / (n + 2), (sb + 1) / (n + 2)
        w = 0.5 * (1 + math.erf((q - p) / math.sqrt(p * (1 - p) / (n + 3) + q * (1 - q) / (n + 3)) / math.sqrt(2)))
        if not 1 - grenze < w < grenze:
            return n
    return None


for pa, pb in ((0.45, 0.45), (0.4, 0.5), (0.35, 0.5), (0.3, 0.5)):
    e = [duell(pa, pb) for _ in range(1500)]
    f = [x for x in e if x]
    print(f"  echte Siegquoten {pa:.0%} und {pb:.0%}: entschieden {len(f) / len(e):.0%}, dann nach {med(f):.0f} Matches je Seite")

print("\n[Verworfen]")
seit = [r for r in T if r["date"] > "2026-12-10"]
g, s = Counter(), Counter()
for r in seit:
    c = Counter(k for x in r["spur"] for k in {u[0] for u in x["units"] if u[0].endswith("_1")})
    for k in (k for k, v in c.items() if v >= 8):
        g[k] += 1; s[k] += r["erg"] == "S"
print(f"Angstgegner: 'knight' in {g['knight_1']} von {len(seit)} Matches gesehen; häufigste {[(k[:-2], v, s[k]) for k, v in g.most_common(6)]} (Matches, Siege)")
h = defaultdict(list)
for r in M:
    h[r["t"][:2]].append(r["erg"] == "S")
print("Uhrzeit (Siege/Matches):", {k: f"{sum(v)}/{len(v)}" for k, v in sorted(h.items())})
mittel = {e: Counter(z[1].replace("Evo", "") for r in T if r["erg"] == e for z in Z[r["ende"]]) for e in "SN"}
nS, nN = (sum(r["erg"] == e for r in T) for e in "SN")
print("beste Karte, gespielt je Sieg / je Niederlage:", {k: f"{mittel['S'][k] / nS:.1f}/{mittel['N'][k] / nN:.1f}" for k in F})
erst = Counter()
for r in T:
    k = next((k for x in r["spur"] for k in PRINZESS if x["towers"].get(k) == 0), None)
    erst[(k or "keiner").split("_")[0], r["erg"]] += 1
print("Siegchance, wer verliert den ersten Turm, Ergebnis:", dict(erst))
lang = {e: max(len(x) for x in "".join(r["erg"] for r in M).replace("SNU".replace(e, "")[0], " ").replace("SNU".replace(e, "")[1], " ").split()) for e in "SN"}
print("Abzeichen, längste Serie:", lang)
