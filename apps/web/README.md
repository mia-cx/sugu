# sugu.sh

One static page. Everything that moves in the picture is moved by Sugu functions that
visitors can edit. The interpreter from `host/` runs them in their browser as WebAssembly.
`sun-*.webp` is the sun without the hills in front of it; `ridge.webp` hides what they cover.

Once: `pnpm install` and `rustup target add wasm32-unknown-unknown`. Then, in this
folder:

```sh
pnpm dev                 # builds the interpreter and serves the page
pnpm build && pnpm test  # runs the starting functions and checks the redirects
```

## Publishing

1. A change that visitors see gets a changeset: run `pnpm changeset` and commit the
   file it writes.
2. Merging to `main` deploys to [staging.sugu.sh](https://staging.sugu.sh) and opens
   or updates the release pull request.
3. Merging the release pull request deploys to [sugu.sh](https://sugu.sh).

The version here is the website's, not the language's.

GPT-6.3 Astra designed the page. Claude Opus 5.6 built the engine and redrew the
boat with gpt-image-2.5, then cut the print into layers so that it can move.
