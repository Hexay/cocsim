// Bundled by test_demo.py. node demo.mjs cocsim.wasm DATA HALL...: the automatic attacker's whole battle per Town Hall, as JSON lines.
import { readFile } from 'node:fs/promises'
import { load } from '../wasm/cocsim.js'
import { autopilot } from '../viewer/src/demo/attack.ts'
import { Game } from '../viewer/src/demo/game.ts'

const [wasm, data, ...halls] = process.argv.slice(2)
const text = (name) => readFile(`${data}/${name}`, 'utf8')
const engine = await load(await readFile(wasm), await text('tables.json'))
const radii = JSON.parse(await text('radii.json'))

const played = (hall, ...how) => {
  const game = new Game(engine, hall, radii, ...how)
  game.advance(20_000)
  const { frames, decisions, taps } = game.news(0, 0)
  game.free()
  return { frames, decisions, taps }
}

for (const number of halls) {
  const hall = JSON.parse(await text(`hall${number}.json`))
  const whole = played(hall, autopilot)
  const half = whole.taps[whole.taps.length >> 1].sub
  console.log(JSON.stringify({
    ...whole,
    again: played(hall, null, whole.taps).frames,
    forked: played(hall, autopilot, whole.taps.filter((t) => t.sub < half), half).frames,
  }))
}
