"""Fetch the Rust crates of Cargo.lock into Orange/.cache/cargo.
This drive is exFAT and cannot store file dates before 1980, where cargo's own unpacking stops with "os error 87".
So: download from crates.io, compare the SHA-256 with Cargo.lock, unpack without dates, mark as done for cargo."""
import concurrent.futures as cf, hashlib, io, pathlib, tarfile, tomllib, urllib.request

root = pathlib.Path(__file__).resolve().parent.parent
lock = tomllib.loads((root / "app/src-tauri/Cargo.lock").read_text("utf-8"))["package"]
reg = root / ".cache/cargo/registry"
idx = next((reg / "index").iterdir()).name
cache, src = reg / "cache" / idx, reg / "src" / idx
cache.mkdir(parents=True, exist_ok=True); src.mkdir(parents=True, exist_ok=True)

def one(p):
    n = f"{p['name']}-{p['version']}"; f = cache / f"{n}.crate"; d = src / n
    if (d / ".cargo-ok").exists():
        return 0
    data = f.read_bytes() if f.exists() else b""
    if hashlib.sha256(data).hexdigest() != p["checksum"]:
        req = urllib.request.Request(f"https://static.crates.io/crates/{p['name']}/{n}.crate", headers={"User-Agent": "crate-fetch"})
        data = urllib.request.urlopen(req, timeout=60).read()
        if hashlib.sha256(data).hexdigest() != p["checksum"]:
            raise SystemExit(f"Pruefsumme falsch: {n}")
        f.write_bytes(data)
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as t:
        for m in t:
            to = (src / m.name).resolve()
            if not m.isfile() or not to.is_relative_to(d.resolve()):
                continue
            to.parent.mkdir(parents=True, exist_ok=True)
            to.write_bytes(t.extractfile(m).read())
    (d / ".cargo-ok").write_text('{"v":1}')
    return 1

pk = [p for p in lock if "checksum" in p]
with cf.ThreadPoolExecutor(8) as ex:
    print(sum(ex.map(one, pk)), "neu von", len(pk))
