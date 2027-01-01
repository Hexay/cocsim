# The demo site

A page that plays battles by itself: [the engine in WebAssembly](wasm.md), the [viewer](viewer.md)'s battle screen and
simple shapes, on the starter village of every Town Hall. It is plain files, so any static host can serve it.

```sh
cargo build --lib --release --target wasm32-unknown-unknown
cd viewer && npm ci && npm run build:demo && cd ..
mv viewer/demo-site/demo.html viewer/demo-site/index.html
python -m cocsim.viewer.demo viewer/demo-site/data
cp target/wasm32-unknown-unknown/release/cocsim.wasm viewer/demo-site/data
python -m http.server --directory viewer/demo-site      # to look at it
```

**What is in it.** `data/` holds tables made of the game's data, and no pictures or sounds. Whoever puts the site online
distributes those tables, so read [Supercell's Fan Content Policy](https://www.supercell.com/fan-content-policy) first.
Your own villages, armies and replays are never part of it. `viewer/demo-site/` is not committed.

**How it works.** `viewer/src/demo/answers.ts` answers the calls of `api.ts` in place of the server. Python prepares each
village and army beforehand (`viewer/demo.py`), so the page cannot build others. `demo/game.ts` and `demo/attack.ts` are
`game.py` and `attack.py` in TypeScript: a change to one needs the other, and
[`tests/test_demo.py`](../tests/test_demo.py) fails until both play the same battles.
