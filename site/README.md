# sugu.sh

One static page. The waves in the picture are a Sugu function that visitors can
edit; the interpreter from `host/` runs it in their browser as WebAssembly.

You need the wasm target once: `rustup target add wasm32-unknown-unknown`.

```sh
./build.sh                  # builds public/sugu.wasm
node --test waves.test.mjs  # runs the starting waves with it
npx wrangler dev            # serves the page locally, and builds first
npx wrangler deploy         # puts it on sugu.sh
```

GPT-6.3 Astra designed the page. Claude Opus 5.6 built the engine and redrew the
boat with gpt-image-2.5.
