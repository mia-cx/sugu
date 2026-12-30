// Runs the visitor's functions off the main thread, so the page stays smooth
// and a function that never ends can be stopped.
import { loadSugu } from './engine.js'

let sugu
onmessage = async ({ data: { module, source, calls, more, t } }) => {
  try {
    if (module) {
      sugu = await loadSugu(module)
      sugu.compile(source)
    }
    const moves = {}
    for (const name in calls) {
      const lists = calls[name] ? Array.from({ length: calls[name] }, (_, n) => [n, t, ...(more[name]?.[n] ?? [])]) : [[t]]
      moves[name] = sugu.call(name, lists)
    }
    postMessage({ moves }, Object.values(moves).map(one => one.buffer))
  } catch (error) {
    postMessage({ error: error.message })
  }
}
