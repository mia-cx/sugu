// Runs the visitor's function off the main thread, so the page stays smooth
// and a function that never ends can be stopped.
import { loadSugu } from './engine.js'

let sugu
onmessage = async ({ data: { module, source, rows, t } }) => {
  try {
    if (module) {
      sugu = await loadSugu(module)
      sugu.compile(source)
    }
    const offsets = sugu.moveRows(rows, t)
    postMessage({ offsets }, [offsets.buffer])
  } catch (error) {
    postMessage({ error: error.message })
  }
}
