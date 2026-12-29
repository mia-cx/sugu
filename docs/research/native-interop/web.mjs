// Web half, in Node: linked.wasm holds Sugu's C and the Rust engine in one memory; engine.wasm is
// the engine alone, as JavaScript output would load it. Usage: node web.mjs <directory>
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { Worker, isMainThread, workerData } from 'node:worker_threads';

const SIDE = 64, LEN = SIDE * SIDE * 4, CANCEL_AT = 10;
const directory = isMainThread ? process.argv[2] : workerData.directory;
const load = async (name, imports = {}) =>
	(await WebAssembly.instantiate(await readFile(`${directory}/${name}`), imports)).instance.exports;
const linked = (sugu_task_cancelled) => load('linked.wasm', { env: { sugu_task_cancelled } });

if (isMainThread) {
	const check = (what, test) => { test(); console.log(`ok   web: ${what}`); };

	const app = await linked(() => 0);
	const image = new Uint8Array(app.memory.buffer, app.image(), LEN).fill(10);
	check('linked: Rust edits Sugu storage in place, and JavaScript sees it', () => {
		assert.equal(app.invert(SIDE, SIDE, 0), 0);
		assert.deepEqual([...image.subarray(0, 4)], [245, 245, 245, 10]);
	});
	check('linked: wrong size is invalid-image (2)', () => assert.equal(app.invert(SIDE, 1, 0), 2));
	check('linked: a panic traps instead of returning 13', () =>
		assert.throws(() => app.invert(SIDE, SIDE, 1), WebAssembly.RuntimeError));

	// The worker is inside a synchronous call, so a message could not reach it. A flag can.
	const flags = new Int32Array(new SharedArrayBuffer(8));
	const worker = new Worker(new URL(import.meta.url), { workerData: { directory, flags } });
	const exited = new Promise((resolve, reject) => worker.on('exit', resolve).on('error', reject));
	await Atomics.waitAsync(flags, 1, 0).value;
	Atomics.store(flags, 0, 1);
	Atomics.notify(flags, 0);
	const code = await exited;
	check('linked: main thread cancels a running worker call', () => assert.equal(code, 0));

	const engine = await load('engine.wasm');
	const [data, args] = [engine.dth_alloc(LEN), engine.dth_alloc(24)];
	const pixels = new Uint8Array(engine.memory.buffer, data, LEN).fill(10);
	new Uint32Array(engine.memory.buffer, args, 6).set([data, LEN, SIDE, SIDE, 0, 0]);
	check('separate: JavaScript writes and reads engine memory without a copy', () => {
		assert.equal(engine.dth_apply(args, 0, args + 16), 0);
		assert.deepEqual([...pixels.subarray(0, 4)], [245, 245, 245, 10]);
	});
	check('separate: growing engine memory detaches old views', () => {
		engine.memory.grow(1);
		assert.equal(pixels.length, 0);
		assert.equal(new Uint8Array(engine.memory.buffer, data, 1)[0], 245);
	});
	engine.dth_free(data, LEN);
	engine.dth_free(args, 24);
} else {
	const { flags } = workerData;
	const app = await linked((_task, done) => {
		if (done === CANCEL_AT) {
			Atomics.store(flags, 1, 1);
			Atomics.notify(flags, 1);
			Atomics.wait(flags, 0, 0);
		}
		return Atomics.load(flags, 0);
	});
	const image = new Uint8Array(app.memory.buffer, app.image(), LEN).fill(10);
	assert.equal(app.invert(SIDE, SIDE, 0), 14);
	assert.equal(image[(CANCEL_AT * SIDE - 1) * 4], 245);
	assert.equal(image[CANCEL_AT * SIDE * 4], 10);
}
