/**
 * The Sugu interpreter in this page.
 * @param {WebAssembly.Module} module compiled from sugu.wasm
 */
export async function loadSugu(module) {
  const sugu = (await WebAssembly.instantiate(module)).exports
  const check = ok => {
    if (!ok) throw new Error(new TextDecoder().decode(new Uint8Array(sugu.memory.buffer, sugu.error(), sugu.error_len())))
  }
  const put = text => {
    const bytes = new TextEncoder().encode(text)
    const at = sugu.alloc(bytes.length)
    new Uint8Array(sugu.memory.buffer, at, bytes.length).set(bytes)
    return [at, bytes.length]
  }
  return {
    memory: sugu.memory,
    /** Throws the compiler's errors, one `line:column: message` per line. */
    compile(source) {
      check(sugu.compile(...put(source)))
    },
    /** What `name(number, t)` returns for each number from 0 to `count`, or
     * `name(t)` when `count` is 0. Throws when a call fails. */
    call(name, count, t) {
      check(sugu.call(...put(name), count, t))
      return new Int32Array(sugu.memory.buffer, sugu.results(), count || 1).slice()
    },
  }
}
