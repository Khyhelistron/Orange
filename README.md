# Orange

Desktop-App für Clash Royale. Ein Bot spielt über MuMu, Orange zeigt Matches, Elixier und Türme.

## Entwickeln

Windows, Node 20+, Rust (stable), Python 3.12 für den Dienst.

```powershell
cd app
npm install
npm run dev
```

Das ist nur die Oberfläche im Browser. Die App selbst:

```powershell
cd app
npm run build
cd src-tauri
cargo build --release
```

Ergebnis: `app/src-tauri/target/release/orange.exe`.

Dienst (Python, ohne Pakete):

```bash
cd server
python -m unittest
sudo bash einrichten.sh
```

Oberfläche in `app/src`, Rust in `app/src-tauri/src`, Dienst in `server`. Texte in acht Sprachen: `app/src/strings.json`.
