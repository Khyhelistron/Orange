"""Nimmt neue Texte auf: python texte-dazu.py neu.json, darin {schluessel: [de,en,fr,es,it,pt,ru,zh]}. Eine Sperre laesst mehrere nacheinander schreiben."""
import json, os, re, sys, time
D = os.path.dirname(os.path.abspath(__file__)); Z = D + '/../app/src/strings.json'; S = D + '/texte.sperre'
neu = json.load(open(sys.argv[1], encoding='utf-8'))
for k, v in neu.items():
    assert re.fullmatch(r'[a-z0-9_]+', k) and len(v) == 8 and all(isinstance(x, str) and x.strip() for x in v), f'{k}: acht Texte noetig'
    assert len({tuple(sorted(set(re.findall(r'\{(\w+)', x)))) for x in v}) == 1, f'{k}: Platzhalter verschieden'
for _ in range(100):
    try: os.close(os.open(S, os.O_CREAT | os.O_EXCL)); break
    except FileExistsError: time.sleep(0.2)
else: sys.exit('gesperrt')
try:
    s = json.load(open(Z, encoding='utf-8')); s.update(neu)
    with open(Z + '.neu', 'w', encoding='utf-8') as f: f.write('{\n' + ',\n'.join(f' {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}' for k, v in s.items()) + '\n}\n')
    os.replace(Z + '.neu', Z); print(len(neu), 'Texte aufgenommen,', len(s), 'insgesamt')
finally: os.remove(S)
