"""Neue Texte einpflegen: design/texte-neu*.json {schluessel: [de, en]} -> app/src/strings.json.
Sprachen, die noch fehlen, bekommen den englischen Text und stehen danach in design/texte-offen.json."""
import json, pathlib
hier = pathlib.Path(__file__).parent; ziel = hier.parent / "app/src/strings.json"
alt = json.loads(ziel.read_text(encoding="utf-8")); neu = {}
for f in sorted(hier.glob("texte-neu*.json")): neu |= json.loads(f.read_text(encoding="utf-8"))
offen = {}
for k, v in neu.items():
    if len(v) == 8: alt[k] = v; continue
    reihe = alt.get(k)
    if reihe and reihe[:2] == v: 
        if reihe[2] == v[1] and reihe[6] == v[1]: offen[k] = v
        continue
    alt[k] = v + [v[1]] * 6; offen[k] = v
tmp = ziel.with_suffix(f".{__import__('os').getpid()}.tmp")
tmp.write_text("{\n" + ",\n".join(f" {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}" for k, v in alt.items()) + "\n}\n", encoding="utf-8"); tmp.replace(ziel)
(hier / "texte-offen.json").write_text(json.dumps(offen, ensure_ascii=False, indent=1), encoding="utf-8")
print(len(alt), "Texte,", len(offen), "noch zu uebersetzen")
