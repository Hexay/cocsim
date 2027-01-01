// The engine in a browser, a worker or Node. See docs/wasm.md.

/** A battle the engine cannot play exactly, or a fault in it. */
export class Unsupported extends Error {}

/**
 * @param {BufferSource | WebAssembly.Module} wasm cocsim.wasm
 * @param {string} tables the text of tables.json
 * @returns {Promise<Engine>}
 */
export async function load(wasm, tables) {
  const module = wasm instanceof WebAssembly.Module ? wasm : await WebAssembly.compile(wasm)
  return new Engine(await WebAssembly.instantiate(module, {}), tables)
}

class Engine {
  #wasm
  #tables
  #fault = null

  constructor(instance, tables) {
    this.#wasm = instance.exports
    this.#wasm.setup()
    this.#tables = this.made(this.call('tables_new', ...this.text(tables)))
    this.call('fields')
    /** observation list -> its columns */
    this.fields = JSON.parse(this.reply())
  }

  /** Plays a whole battle and returns what `Result.raw` is in Python. `end`: a sub-step to stop at. */
  run(input, { end = -1, trace = false, digest = false } = {}) {
    const ok = this.call('tables_run', this.#tables, ...this.text(JSON.stringify(input)), end, trace, digest)
    const out = JSON.parse(this.checked(ok))
    const leftOut = [...Object.keys(out.setup), ...Object.keys(out.stops)].join('; ')
    if (out.hard_stop || leftOut) throw new Unsupported(out.hard_stop || leftOut)
    if (!out.over && end < 0) throw new Unsupported('the battle did not end')
    return out
  }

  /** A battle to play step by step, at the sub-step the input's `start` names. */
  start(input, { digest = false } = {}) {
    const at = this.call('session_new', this.#tables, ...this.text(JSON.stringify(input)), digest)
    const session = new Session(this, this.made(at), 0)
    session.step(input.start ?? 0)
    return session
  }

  // The rest is for Session.

  /** A fault leaves the instance's memory in an unknown state, so every later call repeats it. */
  call(name, ...args) {
    if (this.#fault) throw new Unsupported(this.#fault)
    try {
      this.#wasm.reply_clear() // so that after a fault the reply is the fault's, if it left one
      return this.#wasm[name](...args)
    } catch (e) {
      this.#fault = this.reply() || String(e)
      throw new Unsupported(this.#fault)
    }
  }

  text(string) {
    const bytes = new TextEncoder().encode(string)
    const at = this.call('alloc', bytes.length)
    new Uint8Array(this.#wasm.memory.buffer, at, bytes.length).set(bytes)
    return [at, bytes.length]
  }

  reply() {
    const { memory, reply_at, reply_len } = this.#wasm
    return new TextDecoder().decode(new Uint8Array(memory.buffer, reply_at(), reply_len()))
  }

  checked(ok) {
    const reply = this.reply()
    if (!ok) throw new Unsupported(reply)
    return reply
  }

  made(handle) {
    if (!handle) throw new Unsupported(this.reply())
    return handle
  }
}

class Session {
  #engine
  #at
  #failed = null

  constructor(engine, at, sub) {
    this.#engine = engine
    this.#at = at
    this.sub = sub
  }

  #call(name, ...args) {
    if (this.#failed) throw new Unsupported(this.#failed)
    return this.#engine.call(name, this.#at, ...args)
  }

  /**
   * Queues an action for the next sub-step; returns null, or why the game refuses it. Positions are in 1/512 tile.
   * @param {'deploy' | 'spell' | 'hero' | 'ability' | 'redeploy' | 'surrender'} kind
   * @param {{ data?: number, x?: number, y?: number, castle?: boolean }} [what] `data`: a GlobalID, or a recall's list
   */
  act(kind, { data = 0, x = 0, y = 0, castle = false } = {}) {
    return this.#engine.checked(this.#call('session_act', ...this.#engine.text(kind), data, x, y, castle)) || null
  }

  /** Plays up to `n` sub-steps of 16 ms, fewer when the battle ends, and returns how many. */
  step(n = 1) {
    const played = this.#call('session_step', n)
    if (played < 0) {
      this.#failed = this.#engine.reply()
      throw new Unsupported(this.#failed)
    }
    this.sub += played
    return played
  }

  /** What the attacker sees; `revealAll` adds what the game hides. */
  observe({ revealAll = false } = {}) {
    this.#call('session_observe', revealAll)
    return JSON.parse(this.#engine.reply())
  }

  shots() {
    this.#call('session_shots')
    return JSON.parse(this.#engine.reply())
  }

  summary() {
    this.#call('session_summary')
    return JSON.parse(this.#engine.reply())
  }

  /** An independent copy that can go another way. */
  fork() {
    return new Session(this.#engine, this.#call('session_fork'), this.sub)
  }

  /** Gives the battle's memory back. The session is of no use afterwards. */
  free() {
    if (this.#at) this.#engine.call('session_free', this.#at)
    this.#at = 0
    this.#failed = 'the session was freed'
  }
}
