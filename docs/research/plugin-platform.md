# What the core provides when the app is plugins

> **Status:** Recommendation for [issue 18](https://github.com/mia-cx/sugu/issues/18),
> 2026-12-29. Proposed, not adopted. Nothing here was prototyped. Statements about
> other systems cite their makers' documentation or source; statements about
> Ditherette cite its `main` at `bccea972`.

**Conclusion.** Keep six services in the core: plugin loading, the extension-point
registry, the document with its undo history, the image pipeline runner, the window
shell, and access to the platform. Every image feature is a plugin. The document
stores the pipeline as a graph of operations, so a layers plugin adds a "blend"
operation and the core never learns the word "layer".

Do not make the preview, undo, window system or palette-matching maths into plugins.
Each would cost more than it gives.

## What other systems do

### What stays in the core, and how plugins add to it

| System | Core keeps | Plugins add | Interface |
| --- | --- | --- | --- |
| VS Code | Editor, windows, the page itself | [Declared contributions](https://code.visualstudio.com/api/references/contribution-points): commands, menus, views, custom editors | Native views, or a web page in a panel. [No access to VS Code's own page](https://code.visualstudio.com/api/extension-capabilities/overview#restrictions) |
| Figma | Document, canvas, renderer | Actions that edit the document | [One dialog per plugin](https://www.figma.com/blog/an-update-on-plugin-security/), an isolated web page |
| Obsidian | Files, workspace, editor | [Commands, views, settings, Markdown processors](https://github.com/obsidianmd/obsidian-api/blob/3dd534d82a0bba0cc383657c95d83fa351646d72/obsidian.d.ts) | Direct access to the page |
| Zed | Editor and all of its interface | [Languages, debuggers, themes, snippets](https://zed.dev/docs/extensions/developing-extensions) | None: its [plugin interface file](https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_api/wit/since_v0.8.0/extension.wit) has no drawing or window calls |
| Blender | Data, undo, renderer | Operators, panels, node types | Panels drawn through Blender's own controls |
| Bevy | An app object and a scheduler | Everything else, [including the renderer and windows](https://bevy.org/learn/quick-start/getting-started/plugins/) | Whatever a plugin draws |
| OBS | Audio and video pipeline, scenes | [Sources, filters, outputs, encoders](https://docs.obsproject.com/plugins) | [Settings described as data](https://docs.obsproject.com/reference-properties); OBS builds the controls |
| CLAP (audio) | The host owns the graph, the project and the undo list | [Audio processors with parameters](https://github.com/free-audio/clap/blob/e0657772aac32bb40ab383d9bc2e342ee77aab6a/include/clap/plugin.h) | Its own window [embedded in the host's](https://github.com/free-audio/clap/blob/e0657772aac32bb40ab383d9bc2e342ee77aab6a/include/clap/ext/gui.h) |

Bevy is the only one here where nearly everything is a plugin. Its plugins are Rust
code compiled into the game, so the game's developer resolves every conflict before
users see it. Ditherette's users install plugins into a finished app.

### How plugins work together, and what happens when they clash

| System | Plugin to plugin | Versions and dependencies | Order and conflicts |
| --- | --- | --- | --- |
| VS Code | An extension [returns an object others can call](https://github.com/microsoft/vscode/blob/ad79150669ec7bdb26575cddb46783b9c3595d87/src/vscode-dts/vscode.d.ts#L17709-L17742) | Minimum app version, plus a list of required extension names | Loads on demand. A missing dependency [stops activation](https://github.com/microsoft/vscode/blob/ad79150669ec7bdb26575cddb46783b9c3595d87/src/vs/workbench/api/common/extHostExtensionActivator.ts#L313). A second command with the same name [throws](https://github.com/microsoft/vscode/blob/ad79150669ec7bdb26575cddb46783b9c3595d87/src/vs/workbench/api/common/extHostCommands.ts#L163) |
| Figma | [Shared data attached to document objects](https://github.com/figma/plugin-typings/blob/6ae17129b72a124c5be23eec052b9d655dd7f05a/plugin-api.d.ts#L6552-L6572), readable by any plugin | The plugin [names the interface version it uses](https://developers.figma.com/docs/plugins/manifest/) and Figma does not upgrade it. Plugin updates [reach every open file at once](https://www.figma.com/blog/an-update-on-plugin-security/) | [One plugin runs at a time](https://help.figma.com/hc/en-us/articles/360042532714-Use-plugins-in-files) |
| Obsidian | No documented route found | [Minimum app version](https://docs.obsidian.md/Reference/Manifest); no dependency field | Numeric sort order for processors. Authors are told [not to set default shortcuts](https://docs.obsidian.md/Plugins/Releasing/Plugin+guidelines), because they clash |
| Zed | An extension can [add settings to another's language server](https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_api/wit/since_v0.8.0/extension.wit#L119) | The app [still carries every plugin interface since 0.0.1](https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_host/src/wasm_host/wit.rs#L53-L68) | Extension names [must be unique](https://zed.dev/docs/extensions/publishing/prerequisites) in the registry |
| Blender | Add-ons that need each other are [bundled together](https://docs.blender.org/manual/en/latest/advanced/extensions/addons.html) | [Minimum Blender version](https://docs.blender.org/manual/en/latest/advanced/extensions/getting_started.html). An add-on [may not install another](https://developer.blender.org/docs/handbook/extensions/addon_guidelines/) | Each must check whether a type is already registered |
| Bevy | Shared data and events in one world | Cargo. [Declaring that one plugin needs another](https://github.com/bevyengine/bevy/issues/69) has been an open request since 2020 | Explicit "before" and "after". Adding a plugin twice [stops the program](https://github.com/bevyengine/bevy/blob/2aa789046b71d71793539c53e8fad06e2aae79c6/crates/bevy_app/src/plugin.rs) |
| OBS | Through shared scenes and sources | [Plugins built for a newer OBS are refused](https://github.com/obsproject/obs-studio/blob/1aa92f2402ef4ef79c867e412a57ddc2f344e276/libobs/obs-module.c#L175) | A second source with the same name [is rejected](https://github.com/obsproject/obs-studio/blob/1aa92f2402ef4ef79c867e412a57ddc2f344e276/libobs/obs-module.c#L1052). A hook runs after all plugins load |
| CLAP | Through the host's audio graph | Every 1.x plugin loads in every 1.y host. Each optional feature is [looked up by name](https://github.com/free-audio/clap#extensions), and the name carries a version, such as `clap.undo/4` | Left to the host |

### A slow or broken plugin

| System | Effect on the app |
| --- | --- |
| VS Code | Extensions run in [a separate process](https://code.visualstudio.com/api/advanced-topics/extension-host), so typing and saving survive. No reply for [3 seconds](https://github.com/microsoft/vscode/blob/ad79150669ec7bdb26575cddb46783b9c3595d87/src/vs/workbench/services/extensions/common/rpcProtocol.ts#L119) marks it unresponsive. After [3 crashes in 5 minutes](https://github.com/microsoft/vscode/blob/ad79150669ec7bdb26575cddb46783b9c3595d87/src/vs/workbench/services/extensions/common/abstractExtensionService.ts#L1573-L1574) it stops restarting by itself. |
| Figma | Plugins share the app's main thread. An endless loop [freezes the tab](https://developers.figma.com/docs/plugins/frozen-plugins/), and Cancel cannot be clicked. |
| Obsidian | All plugins [load before the user can do anything](https://docs.obsidian.md/plugins/guides/load-time), so one slow start delays the app. |
| Zed | WebAssembly. A long call is [made to yield about every 100 ms](https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/crates/extension_host/src/wasm_host.rs#L510-L555). I found no limit that ends it. |
| Blender | Python in the same process. Keeping a reference to data across an undo [can crash Blender](https://docs.blender.org/api/current/info_gotchas_crashes.html). |
| OBS | Scripts get the whole C interface, so a bad one can [leak memory or crash the program](https://docs.obsproject.com/scripting). I found no time limit in the Lua host. |
| CLAP | The host's choice. Bitwig offers [five levels of isolation](https://www.bitwig.com/learnings/plug-in-hosting-crash-protection-in-bitwig-studio-20/); one groups plugins by maker because some need to talk to each other. |

### What the makers changed or warn about

Few of them write "we regret". These are changes they made and trade-offs they state.

- **Letting plugins draw settings freely.** Obsidian 1.13 [replaced hand-drawn settings pages with descriptions](https://docs.obsidian.md/plugins/guides/migrate-declarative-settings), so the app can handle drawing, search, saving and validation. OBS started with descriptions.
- **Promising the whole document at once.** Figma began loading pages on demand in 2023 and had to [replace a long list of plugin calls with waiting versions](https://developers.figma.com/docs/plugins/migrating-to-dynamic-loading/). Old plugins can force a 20 to 30 second load.
- **Assuming every window exists.** Obsidian 1.7.2 started [creating windows only when visible](https://docs.obsidian.md/plugins/guides/defer-views), which broke plugins that looked inside them.
- **Sharing one language engine.** Figma [moved plugins to a separate engine](https://www.figma.com/blog/an-update-on-plugin-security/) soon after launch, when flaws let code escape. It could switch quickly because the engine was replaceable.
- **Copying the document to the plugin.** Figma's first design did this and [was dropped as too slow](https://www.figma.com/blog/how-we-built-the-figma-plugin-system/) for large files.
- **A special graph language for rendering.** Bevy 0.19 [removed its separate render graph](https://bevy.org/learn/migration-guides/0-18-to-0-19/#render-graph-as-systems) and uses its ordinary scheduler.
- **Names without an owner.** Blender 4.2 [added the repository to each add-on's name](https://docs.blender.org/manual/en/latest/advanced/extensions/addons.html#extensions-and-namespace) after clashes. Blender 5.0 [separated plugin-defined data from user data](https://developer.blender.org/docs/release_notes/5.0/python_api/), breaking add-ons that reached into storage directly.
- **Extension points that did not last.** Zed [removed slash commands from extensions](https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/docs/src/extensions/slash-commands.md) and is [retiring another kind](https://github.com/zed-industries/zed/blob/a83ce67129ca2ba66addf5f5707cd2aa775f9f5b/docs/src/extensions/publishing/prerequisites.md).

## The core for Ditherette

| Service | Owns | Does not know |
| --- | --- | --- |
| **Loader** | Finding, checking, starting, limiting and stopping plugins | What any plugin does |
| **Registry** | Extension points and what fills them | Which extension points matter |
| **Document** | Saved records, image data, edits, undo, save and open | What a record's settings mean |
| **Pipeline runner** | Running operations in graph order; caching, cancelling, memory; the Rust engine | Layers, effects, Wplace |
| **Shell** | Windows, menus, shortcuts, theme, the preview canvas, standard controls | What a window is for |
| **Platform access** | Files, clipboard, network, each behind a permission | Who asks, beyond the permission check |

The core does know two domain ideas: **palette** and **colour matching**. Palette
fit, dithering and export all depend on them, and Ditherette is defined as
[palette-limited pixel art](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/CONTEXT.md).

The loader and registry belong in Sugu, not in Ditherette. They are what another
host embeds. That host then writes three things: its list of extension points, the
functions it exposes, and where plugins come from. The other four services are
Ditherette's own. This split keeps embedding close to the effort of embedding Lua.

### Extension points

| Point | A plugin supplies |
| --- | --- |
| `operation` | One pipeline step: inputs, output, settings, and what it reads. Covers adjustments, resizes, dithers and blends |
| `data` | A palette, a dither threshold tile, or error-diffusion weights. No code |
| `importer` | A file type to open, giving an image, a palette or records |
| `exporter` | A file type to write, from the finished image or a palette |
| `command` | A named action, with an optional menu place and suggested shortcut |
| `panel` | A dockable window |
| `editor` | A custom control for one operation's settings, such as the curve graph. Without one, the shell builds controls from the settings description |
| `preview-tool` | A mode on the preview canvas that draws handles and takes pointer input |
| `record` | Saved data that is not a pipeline step, such as map positions |
| `interface` | A typed set of functions other plugins may call |

An `interface` is an extension point defined by a plugin. The built-in points use
the same mechanism, so there is one thing to learn.

`data` deserves the most promotion. The [mobile research](https://github.com/mia-cx/sugu/blob/research/mobile-plugins/docs/research/mobile-plugins.md#what-this-means-for-the-plugin-format)
found that many dither modes differ only in their weights. As data they run in the
Rust loop at full speed and carry no downloaded code.

### Which plugin provides each existing feature

The [menus](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/routes/components/AppBar.svelte),
[windows](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/routes/components/studio/workspace.ts) and
[processing types](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/lib/processing/types.ts) define the current feature set.

| Plugin | Features today | Points used |
| --- | --- | --- |
| Adjustments | Levels, curves, brightness and contrast, exposure, white balance, hue and saturation; the mask on each; the Effects window | operation, editor, panel, command |
| Palette fit | Palette fit and its older form | operation, editor |
| Resize | 10 filters, anchors, scale, stretch, the Dimensions window. One filter in Sugu | operation, panel |
| Dither | 26 modes plus none, strength, serpentine, seed, the Dither window. One mode in Sugu | operation, data, panel |
| Palettes | Palette table, custom palettes, tags, 9 export formats, pixel counts | panel, importer, exporter, data |
| Images | Open PNG, JPEG, WebP and GIF; export indexed PNG | importer, exporter |
| Crop | Crop, crop to content | operation, preview-tool, command |
| Scopes | Histogram, waveform, parade, vectorscope, chromaticity | panel |
| Wplace | Its palette, `.wplace` files, canvas placement | data, exporter, importer, record |
| Batch | Folder, per-image changes, positions, group view, ZIP | panel, record, command |
| Usage data | The optional anonymous export event | command, with network permission |
| *Core* | Preview and its compare modes, zoom, undo, windows, theme, colour matching, performance display | |

These ship inside the app as built-in plugins, compiled with it. They use the same
declarations as third-party plugins and can be turned off. They need no download, no
separate process and no startup cost beyond the registry. The website's guides stay
outside the app.

**Batch is the best test of the core after layers.** It needs to render another
document with a few settings changed, in the background, without touching the
screen. Today it does this by [writing into the editor's own state](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/lib/stores/batch.ts).
The runner should offer "render this document with these changes" to any plugin.

## The pipeline as a graph

Today's order is fixed: effects, resize, dither and match, output. The
[engine's recipe](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/packages/ditherette/src/types.ts)
has a named slot for each. A layer has no slot.

In the proposal, the document holds operations that point at their inputs:

```text
photo ─► levels ─► curves ─► resize ─► dither ─► output
```

Each operation declares:

- **Inputs**, one of them marked **main**. Turning an operation off passes its main input through. CLAP marks a [main port](https://github.com/free-audio/clap/blob/e0657772aac32bb40ab383d9bc2e342ee77aab6a/include/clap/ext/audio-ports.h) the same way.
- **Output kind**: `Image` or `Indexed`. The runner refuses a mismatch, so no adjustment can land after dithering.
- **What it reads**: one colour, the same pixel, a radius, or the whole image. The runner uses this to combine, split and cache work.
- **Shared inputs**: palette or colour matching, if it uses them.
- **Settings** with types, defaults, limits and a version.
- **The work**: a named engine operation, a Sugu function, or data.

Order comes only from the document. It never depends on which plugin loaded first,
and there are no hooks that rewrite the pipeline behind the user's back.

### Keeping it fast

The engine gets its speed from seeing several steps at once. It folds
per-channel steps into one table and
[remembers results per colour](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/crates/ditherette-wasm/src/prod/effects/README.md).
Calling it one step at a time would lose that. Two rules protect it:

1. **Neighbouring engine operations go to Rust as one call.** With only built-in steps, the runner produces the same recipe as today.
2. **A third-party step that reads one colour runs once per distinct colour.** The editor [already treats its own effects this way](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/lib/processing/worker-pipeline.ts). An image has at most 16.8 million RGB colours, and often far fewer than its pixels.

A third-party step in the middle of a chain still has a price. The engine carries
unrounded values between effects and rounds once at the end. Its public calls take
and return bytes, so a plugin between two effects adds a rounding step. The
[GPU proposal](https://github.com/mia-cx/sugu/blob/research/gpu-execution/docs/research/gpu-execution.md)
is also bytes only at first.

## A layers plugin, start to finish

[Ditherette issue 236](https://github.com/mia-cx/ditherette/issues/236) wants image
layers and adjustment layers in one list, where an adjustment changes everything
below it. That is already what a chain does. The plugin adds one operation:

```text
operation acme/layers/blend
  inputs    below: Image (main)    above: Image
  output    Image, the size of below
  reads     the same pixel
  settings  mode, opacity          version 1
  runs      blendPixel
```

```sugu
fn blendPixel(p: Pixel, below: &Image, above: &Image, s: &BlendSettings) -> Rgba8
```

Declaration syntax belongs to the plugin-format ticket. This shows the content only.

**Add image layer** runs the importer, then makes one edit:

```text
before   photo ─► levels ─► resize ─► dither ─► output

after    photo ─► levels ─► blend ─► resize ─► dither ─► output
                              ▲
                   logo ──────┘
```

- An adjustment above `blend` affects everything below it. An adjustment between `logo` and `blend` affects only the logo.
- The Layers window walks the chain through `below`. It shows `blend` steps as image layers and other steps as adjustment layers.
- The Effects window lists the same chain. It shows `blend` as a row it can hide, move and rename, because every operation has a name and an on/off switch.
- Selecting a layer sets the document's **selected operation**, which the core stores. "Add levels" inserts after the selection, so it lands in the right layer. Neither plugin knows the other exists.

What this needs beyond today's designs:

- The GPU proposal passes one image to a function. Blending needs **two images and a settings record**.
- It offers a read that extends the edge pixel. Layers of different sizes need one that returns transparent outside the image.
- The fast source preview relies on a colour index of one source image. Steps above a blend need a new index whenever something below changes, or a slower path.

No engine change is needed to try it. The engine already offers effects, resize and
dither as separate calls, so the runner can blend between them.

## How two plugins cooperate

Use the first of these that works:

1. **Through the graph.** A grain adjustment works inside a layer with no code for it.
2. **Through the document.** Plugins may read any record's type, name and inputs, and the selection. Settings are readable only if the owning plugin publishes their description. Only the owner writes them.
3. **Through an interface.** Layers offers `acme/layers@1` with functions such as `addAbove`. A text plugin declares that it uses it, as required or optional.

```text
text plugin   uses   acme/layers@1  optional
              with it      "Add text" adds a layer
              without it   "Add text" is greyed out and names what is missing
```

Rules for versions:

- Depend on an **interface and its major version**, never on a plugin's version number. Another plugin may offer the same interface.
- A breaking change is a new interface name, `acme/layers@2`. A plugin may offer both for a while.
- One version of each plugin is installed. Code libraries are bundled inside the plugin, so two plugins cannot disagree about one.
- Circular requirements are refused at install.
- The app keeps old versions of its own points working. Zed shows the price: ten frozen interface versions in the app. Publish few points, and publish them late.

Rules for order and conflicts:

- All contributions are declared as data. The registry is complete before any plugin code runs, and code loads on first use.
- Every name starts with its publisher and plugin, so names cannot clash.
- Menus sort by declared group, then name.
- A user's shortcut beats the app's, which beats a plugin's. If two plugins suggest the same one, neither gets it and the shortcut list says so.

## When a plugin is slow or broken

| Failure | What the user sees |
| --- | --- |
| Operation fails or runs out of its limit | The last good picture stays, marked out of date. The step shows the error with Retry and Turn off. Export waits. |
| Operation is slow | Progress and Cancel. A newer edit cancels the older run. |
| Panel or control fails | That window shows the error and Reload. The rest works. |
| Command fails | All its edits are undone together. |
| Plugin fails 3 times in 5 minutes | It turns off until the user turns it on. The numbers are VS Code's. |
| App does not start properly | Next start offers to open with third-party plugins off. |

A failed step is never skipped silently. That would export a different picture.

The [embedding prototype](../embedding.md) stops a script that uses up its fuel. It
still lacks a memory limit, cancellation from outside, unloading, and a limit on
time spent inside host functions. All four are needed before third-party plugins.

## When a document's plugin is missing

Today's app discards what it does not know: loading saved effects
[filters out any step it does not recognise](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/lib/stores/effects.ts#L18-L29).
With third-party plugins that would destroy work.

OBS keeps an unknown source's [name](https://github.com/obsproject/obs-studio/blob/1aa92f2402ef4ef79c867e412a57ddc2f344e276/libobs/obs-source.c#L482)
and [settings](https://github.com/obsproject/obs-studio/blob/1aa92f2402ef4ef79c867e412a57ddc2f344e276/libobs/obs.c#L2454).
Blender [keeps custom nodes](https://github.com/blender/blender/blob/dbd83865b3a3fb69d382a1c37dbde521e6517ac1/source/blender/blenkernel/intern/node.cc#L5970-L6010)
whose add-on is absent, but drops the stored data of unknown built-in ones.

Every saved record therefore has two parts:

| Readable by the core | Kept exactly as saved |
| --- | --- |
| Id, type, plugin and version, name, on/off, inputs, image data it uses | Settings |

Inputs and image data must be in the readable part. Otherwise the core could delete
an image that a missing plugin still needs.

On opening:

1. The document opens. Its last finished picture was saved with it, and is shown and can be exported.
2. The unknown step appears by name with **Install** and **Bypass**.
3. Other settings can be edited, but nothing downstream of the step renders until the user picks one.
4. Bypass passes the main input through. It is one undoable edit and keeps the settings.
5. Saving writes the unknown settings back byte for byte.

Settings saved by a newer plugin version count as missing. A newer plugin reading
older settings supplies an upgrade step. How upgrades are tested is a separate
question on the [planning map](https://github.com/mia-cx/sugu/issues/11).

## Undo across plugins

The core owns one history. Plugins change the document only inside a named edit and
write no undo code:

```text
edit "Add image layer"
  add record   logo
  add record   blend
  reconnect    resize.main = blend
```

- The core keeps the records before and after. Unchanged records are shared, so a step costs little. The app already keeps [100 steps of settings](https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/lib/stores/history.ts) this way.
- If a command calls another plugin, both sets of changes join **one step**. If either fails, all of it is rolled back.
- Standard controls group a drag into one step, as the app does now. A custom control reports the start and end of a drag.
- Undo works after the plugin is turned off, because it restores data and calls no plugin code.
- Image data in history is shared and never changed. The history has a size limit in bytes as well as steps.
- Zoom, window layout and preferences stay outside. Files written and network requests cannot be undone.

CLAP's [draft undo design](https://github.com/free-audio/clap/blob/e0657772aac32bb40ab383d9bc2e342ee77aab6a/include/clap/ext/draft/undo.h)
reached the same conclusion: after considering several designs it chose one history
in the host, with saved state as the default. VS Code's custom editors and
[OBS](https://docs.obsproject.com/reference-frontend-api) instead ask each plugin for undo and redo
functions. Every plugin must then get them right.

## Where a plugin costs more than it gives

| Keep in the core | Why |
| --- | --- |
| Undo, saving, the document | Everything depends on them. A replacement could lose work. |
| Preview canvas | It ties together zoom, tools, the GPU and image memory. `preview-tool` covers what others would add. |
| Windows, menus, standard controls | Accessibility and consistent behaviour come from having one. |
| Colour-matching formulas | They run in the innermost loop of matching and dithering, and dither modes build search tables around them. |
| Adaptive placement | It shapes every dither mode. The engine hands its result to a mode as an input. |
| Colour conversion | Two versions of Oklab would give two pictures. |

Two smaller limits:

- **Do not make each effect its own plugin.** A plugin is what a user installs or removes. One Adjustments plugin with six effects is easier to manage and lets the engine combine them.
- **Do not let plugins replace built-in ones silently.** They add alternatives, and the user or document picks.

This narrows "the app itself is modular plugins" to "every feature is a plugin, on a
small fixed core". The app could still leave out any row of the feature table.

## The biggest risk

**Publishing the operation interface too early.** It is the hardest part to change
later, because saved documents and every image plugin depend on it. It is also where
the engine's speed and exact output could be lost. Figma and Bevy both had to break
their equivalents.

Before calling it version 1, build three things against it:

1. The Sugu dither, using a threshold pattern such as Bayer.
2. The Sugu resize, using nearest-neighbour.
3. The layers plugin, kept in a separate repository and given no private access.

The first two fit today's fixed pipeline and prove little about the interface. The
third is the real test. The built-in plugins should use the interface from the first
day and may break it freely until then.

## Verified and inferred

**Read directly:** the documentation and source linked above, and Ditherette's
current features, processing order, history and saved-step filtering.

**Inferred, not tested:**

- That grouping neighbouring engine steps keeps today's speed.
- That blending between separate engine calls is fast enough while editing.
- That ten extension points cover every current feature. The feature table was checked by reading, not by building.
- That one interface version per major change is enough in practice.
- That "I found no…" statements about Zed, OBS and Obsidian hold beyond the files I searched.

**Not studied:** permissions, registries, the plugin file format and store rules,
which have their own tickets.

## Decisions for Mia

1. **Core boundary.** Do the preview, undo, windows and colour matching stay in the core? Recommended: yes.
2. **Missing plugin.** Show the saved picture and wait for Install or Bypass, or bypass automatically? Recommended: wait, because bypassing changes the picture.
3. **When the interface is final.** Only after the layers plugin works, or sooner? Recommended: after layers.
4. **Rounding.** May a third-party adjustment between two built-in ones round to bytes in the first version? Recommended: yes, and say so in the plugin documentation.
