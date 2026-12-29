# What a host app writes to support plugins

> **Status:** Recommendation for [issue 29](https://github.com/mia-cx/sugu/issues/29),
> 2026-12-29. Proposed, not adopted. The [prototype](host-api/) is throwaway code on
> today's [embedding API](../embedding.md). It is not a sandbox.

**Recommendation.** The host writes one short Sugu file that says where plugins fit and
what they may touch. It binds a function to each thing they may touch, then calls plugins
by name. The library does the rest: listing, consent, limits, isolation, failures,
unloading, and a text screen to manage it all.

I added the same two extension points to two existing editors, with Lua and with Sugu.
The engine-specific code was **65 lines with Sugu against 315 with Lua** in C, and
**42 against 265** in Rust. Most of that gap comes from having a library at all. A Lua
library with the same features would close much of it.

## The simplest useful host

A program that passes text through every enabled plugin. This is the
[whole file](host-api/minimal/minimal.rs).

```rust
use sugu_host::Host;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    sugu_host::helper();
    let mut plugins =
        Host::new("interface shout@1\npoint filter: fn(line: String) -> String").open("plugins")?;
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.first().is_some_and(|word| word == "plugins") {
        print!("{}", plugins.manage(&words[1..].join(" ")));
        return Ok(());
    }
    let mut line = words.join(" ");
    for filter in plugins.at("filter") {
        match plugins.run("filter", &filter.id, (), &[line.as_str().into()]) {
            Ok(((), changed)) => line = changed,
            Err(why) => eprintln!("{why}"),
        }
    }
    println!("{line}");
    Ok(())
}
```

`shout "hello"` prints the filtered text. `shout plugins` lists what is installed, and
`shout plugins enable demo/case` turns one on. The plugin is a folder with a manifest and
this function:

```sugu
fn upper(line: String) -> String
```

[The same host in C](host-api/minimal/minimal_sugu.c) is 22 lines. The
[least Lua that works](host-api/minimal/minimal_lua.c) is 24, with no limits, list,
permissions or off switch.

## A host with two extension points and a permission

[`editor.sg`](host-api/editor.sg) is the whole contract. Plugin authors read the same file.

```sugu
interface editor@1

/// Read and change any line in the open file.
permission FileEdit
fn lineCount() -> Int needs {FileEdit}
fn lineAt(row: Int) -> String needs {FileEdit}
fn setLine(row: Int, text: String) needs {FileEdit}

/// A command. Gets the line the cursor is on and returns its replacement.
point command: fn(line: String) -> String needs {FileEdit}

/// Text for the status bar, from the line the cursor is on.
point status: fn(line: String) -> String
```

The Rust host binds the three functions. `Draft` is the host's own type.

```rust
Host::new(include_str!("editor.sg"))
    .bind("lineCount", |draft: &mut Draft, ()| Ok(draft.count()))
    .bind("lineAt", |draft: &mut Draft, (row,): (i32,)| draft.line(row))
    .bind("setLine", |draft: &mut Draft, (row, text): (i32, String)| draft.set(row, text))
    .open("plugins")
```

Running a command takes a draft and gives it back only on success:

```rust
let (draft, line) = plugins.run("command", "demo/tidy/trim", draft, &[line.into()])?;
```

The [C interface](host-api/library/include/sugu.h) has eight functions and passes the
draft as a `void *`. If the file and the bound functions disagree, opening fails with a
message that names the function. In C only the names can be checked, not the types.

## What is one line, and what the host decides

| One line | Default |
| --- | --- |
| Start the library: `sugu_host::helper()` first in `main` | Nothing runs until a plugin is used |
| Open a folder of plugins: `.open("plugins")` | Every plugin is off |
| Show and manage plugins: `plugins.manage(line)` | Text in, text out |
| List what fills a point: `plugins.at("command")` | Enabled plugins only, sorted by name |
| Change the limits: `.limits(...)` | 10 million steps and 1 second per call, 64 MB for the helper |
| Ask why a plugin can't run: `plugins.missing(id)` | Not installed, off, or stopped |

| The host decides | Why the library can't |
| --- | --- |
| Whether it has plugins | It links the library or it doesn't |
| Its extension points and their types | They are the app's design |
| Its permissions, each with a sentence for users | Only the host knows what `setLine` means. A permission without a sentence is refused |
| What a draft is, and how to publish it | The document is the app's own type |
| What a missing plugin means | Some documents work without one |
| Where plugins come from and who moderates | Here a folder; the registry is [#28](https://github.com/mia-cx/sugu/issues/28) |

These defaults need no decision: a plugin that fails three times in five minutes is turned
off, an update that wants more access stays off until allowed, and a failed call changes
nothing in the draft's original.

## Lua and Sugu side by side

Both versions do the same things and pass the same [terminal test](host-api/drive.py):
load, list, enable, ask consent, limit steps, time and memory, report errors, stop a
failing plugin, keep a file whose plugin is missing, and unload.

| | kilo (C), Lua | kilo (C), Sugu | kibi (Rust), Lua | kibi (Rust), Sugu |
| --- | ---: | ---: | ---: | ---: |
| Engine-specific lines, with `editor.sg` | 315 | **65** | 265 | **42** |
| Lines either engine needs: hooks, draft, prompt | 96 | 96 | 130 | 130 |
| Steps for the host author | 10 | **5** | 9 | **5** |
| Library names used | 38 | **11** | not counted | not counted |
| Added to the program | **168 KB** | 679 KB | 330 KB | **226 KB** |
| Memory, plugins off | 128 KB | 164 KB | 152 KB | 164 KB |
| Memory, one plugin on | **160 KB** | 324 KB | **184 KB** | 336 KB |
| One call into a plugin | **0.06 µs** | 20–21 µs | not measured | 20–21 µs |

- **Lines** exclude blanks and comments. The Sugu library itself is about 1,550 lines.
- **Memory** is what the app and helper have written, so the system can't drop it. The
  unmodified editors use 104 KB and 136 KB. Counting a fair share of shared program pages,
  one plugin takes kilo from 147 KB to 373 KB with Lua and 989 KB with Sugu.
- **Added size** in C includes Rust's standard library, which kibi already has.
- **Call cost** uses a one-character string. The Lua figure is the plain C API without
  limits. Sugu crosses to another process and back.
- **Where:** Ryzen 9 7950X VM, 24 threads, Linux 6.12, GCC 14.2, Rust 1.97.0, Lua 5.4.9,
  mlua 0.12.3. The machine was busy: load 12–15 throughout. Sizes and memory are
  steady under load; treat timings as approximate. [Raw results](host-api/results.txt).

**Steps with Sugu:** link the library; call `helper()`; write the interface file; bind its
functions; run plugins at each point and show `manage`.

**Steps with Lua in C:** link Lua; make a state per plugin; choose safe libraries and
remove unsafe functions; write each function against Lua's stack; invent a manifest;
count steps and time; cap memory; gate functions by permission; store consent; write the
list, enable and failure screens. `mlua` saves the memory cap.

**Concepts with Sugu:** point, permission, draft, contribution, helper.
**With Lua:** state, stack, registry of globals, protected call, hook, allocator, chunk
mode, plus whatever plugin format the host invents.

Two behaviours differed:

- The `sneaky` plugin edits a file without declaring it. Sugu refuses to turn it on and
  says why: `sneak -> quietly -> setLine uses FileEdit, which the plugin does not declare`.
  Lua turns it on and fails when it runs.
- To list a Lua plugin, the host has to run it. Sugu reads the manifest.

## The screens

| Screen | Library offers | Host draws |
| --- | --- | --- |
| List: name, author, state, what it adds and touches | **Built**, as text | Its own list, from `plugins.list()` |
| Consent before enabling | **Built**, as text, using the host's sentences | A dialog showing `touches` |
| Turned off after failures, with the reason | **Built**, as text | |
| One failed call | The message | Where to show it: a status bar, a toast |
| Missing plugin in a document | The reason | The choice, because it depends on the document |
| Commands, menus, panels | The list for each point | All of it |
| Graphical list and consent window | Proposed, once Sugu can draw one | |

What the text screen shows, from the kilo test:

```text
demo/broken 1.0.0 by Demo (stopped: it used too much memory or crashed. Turned off after 3 failures)
  Adds: command crash, command spin, command greedy
  Touches: Read and change any line in the open file
demo/count 1.0.0 by Demo (on)
  Adds: status words
  Touches: Only what it is given
```

**Without an interface toolkit** a host gets all of this through `manage`:

- A **server** adds `myserver plugins ...`, as the minimal host does. A running server
  calls `reload` afterwards. `Plugins` stays on one thread.
- A **game** passes console lines to `manage`. It should call plugins a few times per
  frame, not per object: 100 calls take about 2 ms.

## Leaving plugins out costs nothing

With the hooks compiled out, kilo is **byte-identical** to the original. Kibi has the same
machine code and size. Its 46 differing bytes are the build ID and, by their count and
section, source line numbers in panic messages.

An app that links the library but has no plugin on starts no helper and runs no plugin
code. It pays the program size, 28–60 KB of memory and one folder read (about 0.2 ms).

## What was hard

**The biggest difficulty for a host is the draft, not the engine.** The app must copy what
a plugin may change, and publish it in one step. Editors with a plain list of lines needed
77 and 96 lines for this and the prompt, whichever engine ran. An app that edits its document in place
everywhere will find this the real work. Lua lets a host skip it, at the price of
half-finished edits when a plugin fails.

Smaller ones:

- **`helper()` must come first in `main`.** The library starts the app's own program again
  as the helper. Forget the line and the first plugin call starts a second copy of the
  app, killed after a second at most, and the error wrongly blames the plugin. The real
  library must detect this. An app that is itself a library can't add the line
  and needs a separate helper file.
- **A crash loses every loaded plugin.** They share the helper. The next call restarts it,
  and only the plugin that was running gets blamed.
- **Host functions block.** The time limit can't interrupt the app's own code.
- **A safe Lua wrapper can still take the app down.** Kibi crashed while I wrote its
  `mlua` version, because a table outlived its Lua state.

## The strongest objection

**Small calls are about 300 times slower than Lua's.** Trimming a file line by line makes three
calls into the app per line. That took 0.07 s for 1,000 lines and 0.67 s for 10,000. At
30,000 lines it passed the one-second limit and was stopped. Lua in the same process has
no such wall.

The answer is to pass whole values: give a plugin the text and take back a list of
changes. The language can't express that yet, because it has no arrays. Interfaces have to
be designed for it, and a host that copies Lua's habit of tiny functions will be slow.

## How others do it

Read from source on 2026-12-29 at the linked revisions.

| | What the host wrote | Limits and permissions | Lesson |
| --- | --- | --- | --- |
| OBS | A scripting library of 176 KB of source with [21 public functions][obs-h], plus its [own window][obs-ui] | [All standard libraries][obs-lua] and the whole OBS interface. The docs warn that a script can [leak memory or crash the program][obs-doc] | Easy for authors, since everything is exposed. The host paid for it in code |
| Neovim | [One Lua state for the whole editor][nvim], with all standard libraries, and a [package manager][nvim-pack] that asks before the first install | None found in the files I read | Consent covers installing, not what a plugin touches |
| WezTerm | [`Lua::new()`][wez] and a 275-line [plugin loader][wez-plugin] that clones a Git address | Standard library except `debug` | The least host code here. A plugin is trusted like the config file |
| Zed | A [WebAssembly host][zed-host], an [interface per kind of extension][zed-proxy] and a [1,656-line screen][zed-ui] | [Running commands, downloads and npm installs][zed-cap] must be granted. Long calls [yield about every 100 ms][zed-yield]; I found no end time | Real isolation, built by the app itself. I found no permissions in its extension screen |
| Extism | [About six lines][extism] to call a function in a WebAssembly file | [Memory, time, network hosts and paths][extism-limits] in a manifest | Closest to this design, and shortest. The host still writes the list, consent, permissions text and drafts |

Extism shows that a tiny call interface is achievable for several host languages. What none
of the five offers other apps is the part users see: what is installed, what it touches,
and how to turn it off. That is where this library earns its place.

## What the prototype fakes

Each is marked `FAKE` in the code.

| Faked | Real version |
| --- | --- |
| The interface file is read by a small line reader | The compiler reads it, once `needs` and `point` exist |
| Five text functions for plugins (`charAt`, `append` and so on) | Sugu's own strings |
| A plugin is an unpacked folder with one source file | A signed [`.sugupkg`](plugin-format.md) |
| The helper has a memory limit but no system-call sandbox | The [per-platform sandbox](plugin-format.md#where-each-target-runs-it) |
| Linux and macOS only, and some of the app's open files can leak into the helper | A clean start on each platform |

Not built: background jobs, documents declaring their plugins to the library, plugins that
call plugins, panels, and any graphical screen.

## Verified and inferred

**Run here:** every row in the comparison table; 24 or 25 terminal checks on each of the
four editors; the app refusing a request that was not granted, even from a hijacked
helper; recovery after the helper is killed; an update asking for more access.

**Inferred:** that a server or game would find `manage` enough; that a GUI app needs one
list and one dialog; that passing whole values fixes the speed; that these line counts
hold for larger apps. I wrote both versions, so neither count is independent. Nothing ran
on macOS, Windows, phones or the web, which can't start a helper this way.

## Decisions for Mia

1. **Helper program.** Reuse the app's own program with one line in `main`, or ship a
   second file? Recommended: reuse, with a second file only for hosts that can't.
2. **Small calls.** Accept about 20 µs per call and design interfaces around whole values,
   or also allow plugins inside the app's process? Recommended: accept it, and test a
   game before deciding otherwise.
3. **Defaults.** 1 second, 10 million steps, 64 MB, and off after three failures in five
   minutes. Recommended: keep them until a real plugin hits one.

## Run it

Needs tmux, GCC, Rust, and the pinned sources, which are not included:
[kilo](https://github.com/antirez/kilo/tree/323d93b29bd89a2cb446de90c4ed4fea1764176e),
[kibi 0.3.3](https://github.com/ilai-deutel/kibi/tree/805819d57228cf4f2b64a7313f6d473348a4a844) and
[Lua 5.4.9](https://www.lua.org/ftp/lua-5.4.9.tar.gz)
(SHA-256 `2335b6c582a52654f94612bf10d2f4672805d05329aa6568b1d8cd9e5c6fb8e6`).

```sh
cd docs/research/host-api
sh build-kilo.sh PATH_TO_KILO PATH_TO_LUA
sh build-kibi.sh PATH_TO_KIBI
python3 drive.py kilo-sugu          # also kilo-lua, kibi-sugu, kibi-lua
python3 measure.py
cargo test --release && cargo run --release --bin checks
cd minimal && cargo run --release -- plugins
```

Each finishes in under a minute. `minimal/bench_lua.c` measures the Lua call.

[obs-h]: https://github.com/obsproject/obs-studio/blob/245e2a85bdd4f24695c6b37fe526303b8ec47c08/shared/obs-scripting/obs-scripting.h#L35-L63
[obs-ui]: https://github.com/obsproject/obs-studio/blob/245e2a85bdd4f24695c6b37fe526303b8ec47c08/plugins/frontend-tools/scripts.cpp
[obs-lua]: https://github.com/obsproject/obs-studio/blob/245e2a85bdd4f24695c6b37fe526303b8ec47c08/shared/obs-scripting/obs-scripting-lua.c#L86-L95
[obs-doc]: https://github.com/obsproject/obs-studio/blob/245e2a85bdd4f24695c6b37fe526303b8ec47c08/docs/sphinx/scripting.rst?plain=1#L23-L30
[nvim]: https://github.com/neovim/neovim/blob/90c88882d50cb28b149de22ba75faed0d9b191f3/src/nvim/lua/executor.c#L1009-L1026
[nvim-pack]: https://github.com/neovim/neovim/blob/90c88882d50cb28b149de22ba75faed0d9b191f3/runtime/doc/pack.txt#L555-L556
[wez]: https://github.com/wezterm/wezterm/blob/5bd1a6af071cb65279e1bd0bd2aa2b455adb0050/config/src/lua.rs#L209-L212
[wez-plugin]: https://github.com/wezterm/wezterm/blob/5bd1a6af071cb65279e1bd0bd2aa2b455adb0050/lua-api-crates/plugin/src/lib.rs
[zed-host]: https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_host/src/wasm_host.rs
[zed-proxy]: https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension/src/extension_host_proxy.rs#L58-L82
[zed-ui]: https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extensions_ui/src/extensions_ui.rs
[zed-cap]: https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_host/src/capability_granter.rs#L23-L67
[zed-yield]: https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_host/src/wasm_host.rs#L520-L553
[extism]: https://github.com/extism/extism/blob/1a5bde176874640d111e4047baa8087438a1917e/runtime/README.md#creating-a-plug-in
[extism-limits]: https://github.com/extism/extism/blob/1a5bde176874640d111e4047baa8087438a1917e/manifest/src/lib.rs#L265-L286
