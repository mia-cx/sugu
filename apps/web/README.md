# sugu.sh

One static page. The waves in the picture are a Sugu function that visitors can
edit; the interpreter from `host/` runs it in their browser as WebAssembly.

Once: `pnpm install` and `rustup target add wasm32-unknown-unknown`. Then, in this
folder:

```sh
pnpm dev                 # builds the interpreter and serves the page
pnpm build && pnpm test  # runs the starting waves and checks the redirects
```

## Publishing

1. A change that visitors see gets a changeset: run `pnpm changeset` and commit the
   file it writes.
2. Merging to `main` deploys to [staging.sugu.sh](https://staging.sugu.sh) and opens
   or updates the release pull request.
3. Merging the release pull request deploys to [sugu.sh](https://sugu.sh).

The version here is the website's, not the language's.

GPT-6.3 Astra designed the page. Claude Opus 5.6 built the engine and redrew the
boat with gpt-image-2.5.
