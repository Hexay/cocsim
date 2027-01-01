// node wasm.mjs cocsim.wasm tables.json input.json...: each battle's digest, run whole and stepped, as JSON lines.
import { readFile } from 'node:fs/promises'
import { load, Unsupported } from '../wasm/cocsim.js'

const [wasm, tables, ...inputs] = process.argv.slice(2)
const module = await WebAssembly.compile(await readFile(wasm))
const text = await readFile(tables, 'utf8')
const engine = await load(module, text)

const refused = (f) => {
  try {
    f()
  } catch (e) {
    if (e instanceof Unsupported) return e.message
    throw e
  }
  return null
}

const playOut = (session) => {
  while (!session.observe().over) session.step(200)
  const { digest } = session.summary()
  session.free()
  return digest
}

for (const path of inputs) {
  const input = JSON.parse(await readFile(path, 'utf8'))
  const whole = engine.run(input, { digest: true })
  const session = engine.start(input, { digest: true })
  session.step(700)
  const fork = session.fork()
  console.log(JSON.stringify({ digest: whole.digest, result: whole.result, stepped: playOut(session), forked: playOut(fork) }))
}

const withUnknown = (level) => ({ ...level, buildings: [...level.buildings, { data: 5, x: 1, y: 1 }] })
const input = JSON.parse(await readFile(inputs[0], 'utf8'))
const quitter = engine.start(input)
const acts = [quitter.act('deploy', { data: 1 }), quitter.act('surrender')]
quitter.step(5)
const broken = await load(module, text)
console.log(JSON.stringify({
  acts,
  over: quitter.observe().over,
  unknown: refused(() => quitter.act('dance')),
  empty: refused(() => engine.run({})),
  leftOut: refused(() => engine.run({ ...input, doc: { ...input.doc, level: withUnknown(input.doc.level) } })),
  fault: refused(() => broken.call('session_shots', 0xfffffff0)),
  after: refused(() => broken.run(input)),
}))
