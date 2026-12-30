/**
 * The Sugu interpreter in this page.
 * @param {WebAssembly.Module} module compiled from sugu.wasm
 */
export async function loadSugu(module) {
  const sugu = (await WebAssembly.instantiate(module)).exports
  const check = ok => {
    if (!ok) throw new Error(new TextDecoder().decode(new Uint8Array(sugu.memory.buffer, sugu.error(), sugu.error_len())))
  }
  const put = data => {
    const bytes = typeof data === 'string' ? new TextEncoder().encode(data) : new Uint8Array(data.buffer)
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
    /** What the function `name` returns for each list of arguments. Throws when a call fails. */
    call(name, lists) {
      check(sugu.call(...put(name), ...put(Int32Array.from(lists.flat())), lists[0].length))
      return new Int32Array(sugu.memory.buffer, sugu.results(), lists.length).slice()
    },
  }
}
