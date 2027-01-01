# WebAssembly

The engine alone also builds for `wasm32-unknown-unknown`: battles then run in a web page, a worker or Node, with no
server and no Python. The [demo site](demo.md) is made with it; the [viewer](viewer.md) does not use it.

```sh
rustup target add wasm32-unknown-unknown
cargo build --lib --release --target wasm32-unknown-unknown
# target/wasm32-unknown-unknown/release/cocsim.wasm
cocsim export examples/dragons.json out      # out/tables.json and out/dragons.json
```

[`wasm/cocsim.js`](../wasm/cocsim.js) is a plain ES module around it:

```js
import { load } from './cocsim.js'

const wasm = await (await fetch('cocsim.wasm')).arrayBuffer()
const tables = await (await fetch('tables.json')).text()
const battle = await (await fetch('dragons.json')).json()
const engine = await load(wasm, tables)

engine.run(battle).result                                       // a whole battle

const session = engine.start(battle)                            // or step by step
session.act('deploy', { data: 4000008, x: 3 * 512, y: 21 * 512 })   // null, or why the game refuses it
session.step(31)
session.observe()                                               // rows; engine.fields names the columns
session.free()
```

`act`, `step`, `observe`, `shots`, `summary` and `fork` are those of [stepping](stepping.md). A battle blocks the thread
it runs on, so a page should run whole ones in a worker.

**Inputs.** Python still turns scenarios and replay documents into the engine's input; `cocsim export` writes it. A
scenario without a plan gives a battle to play by hand. `tables.json` is the same for every battle of a content version.
It is made of the game's data, which cocsim does not ship.

**Errors.** A battle that cannot be played exactly throws `Unsupported`. WebAssembly cannot recover from a fault inside
the engine: after one, every call throws the same error, and `load` makes a new engine.

**Exactness.** [`tests/test_wasm.py`](../tests/test_wasm.py) checks on every change that battles have the digests of the
native build. To run it: `COCSIM_WASM=target/wasm32-unknown-unknown/release/cocsim.wasm pytest tests/test_wasm.py`.
