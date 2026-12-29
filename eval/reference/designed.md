
## Approved, not runnable yet

- `Option<T>` is `Some(x)` or `None`. `Result<T, E>` is `Ok(x)` or `Err(e)`. `match value { Ok(x) => f(x) Err(e) => g(e) }` covers every case. `try f()` gives the `Ok` value or returns the `Err`.
- Only a host or a test supplies permissions: `provide {FileRead = reader} { ... }`, where `reader` is a function of the same type. Tests are `test "what it shows" { assert(a == b) }`.
- A callback that needs data gets it with `with:`, as copyable data: `ui#button(label: "x", click: remove, with: tag)` calls `remove(&mut state, tag)`.
- `jobs#start(run: work, with: move data, then: finish)` runs `work(data)` in the background, then `finish(result)`. The app owns the job and can cancel it. There is no `async` or `await`.
- A plugin edits a private draft. The app publishes it once the whole edit succeeds.
