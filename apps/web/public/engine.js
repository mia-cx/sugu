/**
 * The Sugu interpreter in this page.
 * @param {WebAssembly.Module} module compiled from sugu.wasm
 */
export async function loadSugu(module) {
  const sugu = (await WebAssembly.instantiate(module)).exports
  const check = ok => {
    if (!ok) throw new Error(new TextDecoder().decode(new Uint8Array(sugu.memory.buffer, sugu.error(), sugu.error_len())))
  }
  return {
    memory: sugu.memory,
    /** Throws the compiler's errors, one `line:column: message` per line. */
    compile(source) {
      const bytes = new TextEncoder().encode(source)
      const at = sugu.alloc(bytes.length)
      new Uint8Array(sugu.memory.buffer, at, bytes.length).set(bytes)
      check(sugu.compile(at, bytes.length))
    },
    /** What `pixel` returns for each row at time `t`. Throws when a call fails. */
    moveRows(count, t) {
      check(sugu.move_rows(count, t))
      return new Int32Array(sugu.memory.buffer, sugu.rows(), count).slice()
    },
  }
}
