# Which UI behaviour belongs to Sugu on every platform

> **Status:** Recommendation for [issue 19](https://github.com/mia-cx/sugu/issues/19), 2026-12-29. Proposed, not approved.
> Sources were read on that date. All Sugu code here is proposed syntax that the alpha cannot run.

**Recommendation.** Sugu owns one small set of interface elements and one rule for
updating them. It uses the browser's own elements (the DOM) on web, and draws the
elements itself in native apps. Phones use the system's own text field while you type.
GPU canvases are an element like any other on both.

Build the DOM version first. The desktop and mobile apps can ship it inside the
system web view until the native version passes the same tests.

**Variable capture is not needed.** A control names a function and hands it plain data.
Reusable components are the one place where this is clumsy. See [the verdict](#verdict-on-variable-capture).

## What Ditherette needs

Read from the existing app at [`bccea972`][app].

| Control in the editor | Sugu element |
| --- | --- |
| Sliders with a typed number beside them, some on a log scale or a colour gradient | `slider`, `field` |
| Curve points, colour plane, colour wheel, crop handles, before/after divider | `handle` over `draw` |
| Image preview with drag, wheel and pinch | `gpu` |
| Histogram, waveform, vectorscope, chromaticity | `draw` |
| 3D colour scope | `gpu` |
| Reordering effects by dragging, dropping image files | `drag` and `drop` on any element |
| Docked, floating and tabbed windows | `dock`, holding a `slot` per panel |
| Buttons, toggles, selects, menus, dialogs, scrolling lists | one element each |

The whole set is 20 elements: `row`, `column`, `grid`, `stack`, `scroll`, `text`, `image`,
`icon`, `button`, `toggle`, `select`, `slider`, `field`, `menu`, `dialog`, `handle`, `draw`,
`gpu`, `dock`, `slot`.

`handle` earns its place. It is a labelled point that moves in one or two directions
by pointer or arrow keys. Ditherette writes this by hand several times, and its
[colour plane][plane] alone needs about 60 lines to attach, capture, coalesce and clean up pointer events.

Layout follows CSS flexbox, grid and stacking, with typed properties. There are no
selectors and no cascade: they are a second language to learn, and most of
CSS would have to be rebuilt for native.

## What other frameworks do

| Framework | Draws itself | Takes from the platform | Accessibility | Typing and IME | On the web |
| --- | --- | --- | --- | --- | --- |
| Flutter | Everything | Window, input | Own tree. On web it is a hidden DOM copy, [off until the user presses an invisible button][fl-a11y] "for performance reasons" | On web, [a real hidden input element][fl-text] | Canvas. [Not suited][fl-faq] to "text-rich flow-based content" |
| Compose Multiplatform | Everything, with Skia | Window, input | Own tree. Web is [moving to opt-in][cmp-change] in 1.14 alpha | On iOS, [native text input][cmp-ios] is an experimental opt-in | Canvas, [Beta][cmp-stab] |
| Slint | Everything | Window, input | [AccessKit][slint-a11y] on native. Web: ["not available"][slint-web] | Its C++ web backend has [no IME or clipboard][slint-web] | Canvas. "Not recommended for building general-purpose web applications" |
| Dioxus | Nothing on web; Blitz draws HTML and CSS natively | DOM or web view | Browser, or AccessKit in [Blitz][blitz] | Browser, or its own code in Blitz | [DOM][dioxus]. Native drawing is "experimental", Blitz is beta |
| GPUI | Everything | Window, input, menus | AccessKit on [desktop][gpui-a11y]. I found no accessibility code in the web backend | Web: [a hidden text area][gpui-ime] holding part of the document | Canvas, WebGPU then WebGL2 |
| Makepad | Everything | Window, input | Own tree on each platform. On web a [DOM copy, on by default][makepad] | Web: the DOM copy holds real inputs | Canvas |
| Avalonia | Everything, with Skia | Window, input | [Full on desktop, partial on web][av-a11y] | [Full on native, partial on web][av-text] | Canvas |
| React Native | Nothing | [Native views, and native text measurement][rn] | The platform's own | The platform's own | A separate project |
| Blood UI | Everything | Window, input | On [Linux it is compiled off][blood-linux] | Linux: no Wayland IME. Android: [a native text field on top][blood-android] | Canvas plus DOM buttons and inputs |

Three lessons:

1. **Every framework that draws text on a web canvas still needs the DOM.** They put it back as
   hidden inputs and a hidden copy of the tree, or go without accessibility.
2. **Typing is the hardest part to own.** GPUI's web text area carries
   [about 40 lines of comments][gpui-ime] on how much text to mirror and when writing restarts the IME.
3. **Blood is the closest relative and has the same gaps.** A language aimed at agents,
   with a complete UI library, still lacks Linux accessibility and Wayland IME.

### Download size

Measured on 2026-12-29 from deployed demos, as compressed transfer (Brotli, except gzip for Compose). The apps differ, so read these as rough sizes.

| Web app | Code download, without fonts or images |
| --- | ---: |
| Flutter, [Wonderous](https://wonderous.app/web/), WebAssembly build | 2.6 MB (1.35 app, 1.21 renderer) |
| Slint, [gallery](https://snapshots.slint.dev/master/demos/gallery/) | 2.1 MB |
| Compose, [Jetsnack](https://zal.im/wasm/jetsnack/) | 4.3 MB |
| Avalonia, five-control demo | about 13 MB, [its own figure][av-wasm] |
| Dioxus using the DOM, hello world | about 50 KB, [its own figure][dioxus] |
| Text shaping and drawing for Sugu, on its own | 0.62 MB (0.37 for shaping only) |

The last row is my build of Parley and Vello CPU, the libraries recommended below. It has
no fonts, widgets, layout or accessibility. The DOM needs none of it.

## Draw, DOM, or both

| Option | For | Against |
| --- | --- | --- |
| Draw everything everywhere | Looks identical everywhere. One implementation. | At least 0.6 MB more on web before widgets and fonts. Accessibility and typing need a hidden DOM anyway. |
| DOM everywhere, in a system web view | One implementation. Typing, accessibility and text come finished. | Not native. Web engines differ: Windows and Android use [Chromium, while macOS, iOS and Linux use WebKit][tauri]. |
| **DOM on web, drawn on native** | Each platform gets its best result. Web needs no text engine. | Every element is implemented twice, and differences have to be tested. |

I recommend the third, reached through the second. The DOM version runs everywhere
on day one, so Ditherette does not wait for a native text editor on five systems. On iOS a web
view is needed regardless, because [plugin code only runs fast there][mobile].

### What the mix costs

These differ between web and native, and Sugu should say so instead of hiding it.

| Difference | Rule |
| --- | --- |
| Text widths and line breaks | Never promise pixel-equal text. Tests compare structure and tolerances. |
| Fonts | An app that needs matching text ships its font. |
| Layout edge cases | Allow only what both sides support. [Taffy][taffy] implements CSS block, flexbox and grid, so the subset is the overlap. |
| Text fields | Same events, listed below. Selection handles, spellcheck, autofill and menus are the platform's. |
| Scrolling feel, focus ring, menus | The platform's. |
| Browser zoom, find in page, reserved shortcuts | Web only. |
| Shader effects over controls | Not offered. It needs [HTML-in-Canvas][hic], which only [Chromium 157 and later][bcd] has. |
| WebGPU | [Missing][bcd-gpu] in Firefox on Linux and Android, and limited to recent Intel GPUs in Chrome on Linux. `gpu` falls back to WebGL2, then to a CPU-made image. |

The recurring cost is a shared test suite: every element runs the same event and
accessibility cases on both versions before it ships.

### Mixing CPU and GPU parts

`gpu` shows a texture owned by the host, and everything else is an ordinary element.

- **Web:** the GPU canvas is one element and the controls are siblings above it. The browser combines them.
- **Native:** controls are painted on the CPU, changed regions are uploaded, and one GPU pass
  combines them in order. This is the compositor the [GPU research][gpu] describes.

## Libraries for the native version

| Job | Choice | Maturity |
| --- | --- | --- |
| Windows and input | [winit][winit] | Widely used. Stable is 0.30, with 0.31 in beta. **Its text input is not enough on phones or web:** iOS implements only [basic key input][winit-ios], Android only [shows and hides the keyboard][winit-android], and web [returns "not supported"][winit-web]. |
| Text shaping, line breaking, bidirectional text, editing | [Parley][parley] 0.14, using HarfRust | Active and pre-1.0. Has an editor with IME composition. Used by Blitz and Slint. |
| Accessibility | [AccessKit][accesskit] 0.25 | Covers Windows, macOS, Linux, iOS and Android at "rough feature parity", including text fields. No rich text. Its web adapter is only planned, which the DOM makes unnecessary. |
| 2D drawing | [Vello CPU][vello] 0.5, later Vello GPU | Its authors call the CPU version the "most mature choice" and the GPU version [slightly less mature][vello-gpu]. |
| Layout | [Taffy][taffy] 0.17 | Used by Servo and Blitz. |
| GPU | wgpu | Already used by Ditherette's engine. |
| Fallback for drawing and text | Skia | The most proven option, used by Compose and Avalonia. A large C++ dependency. |

Blitz combines most of this list and could be a shortcut. It also carries a full CSS
engine that Sugu does not need, and calls itself [beta, with "many bugs and missing features"][blitz].

## Updating the screen

| | Rebuild and compare (recommended) | Immediate mode | Signals |
| --- | --- | --- | --- |
| How it works | `view` reads the state and returns a tree. The runtime keeps the last tree and applies the differences. | Each control call draws and returns whether it was used. | Each value knows which parts of the screen read it. |
| Without capture | Works. Handlers get the state as an argument. | Works. There are no handlers. | Poor fit. Handlers and effects hold on to shared, changeable values. |
| With Sugu's ownership proposal | `view` borrows the state read-only, then handlers borrow it mutably. The two never overlap. | Drawing needs mutable state. Removing a layer while looping over layers is rejected, because the loop locks the list. | Needs shared mutable cells, which the proposal excludes. |
| Plugin in another process | Send the differences, receive events | Possible with a kept tree underneath | Subscriptions cross the boundary |
| Cost per change | Rebuilds the whole view | Rebuilds the whole view | Smallest |

Immediate mode is the closest rival, and shorter to write. It loses on that ownership conflict,
and because drawing code that also changes state is easy to get wrong.

**Is rebuilding affordable on a cheap Chromebook?** Probably. I rebuilt a whole view in
JavaScript, compared it, updated the DOM and forced layout, once per slider step:

| Elements | Desktop, median | Slowed 6×, median | Slowed 6×, slowest 5% |
| ---: | ---: | ---: | ---: |
| 301 | 0.2 ms | 1.0 ms | 1.7 ms |
| 1,001 | 0.3 ms | 1.6 ms | 3.3 ms |
| 2,501 | 0.5 ms | 3.9 ms | 8.6 ms |

A frame at 60 Hz is 16.7 ms. This is hand-written JavaScript in headless Chromium 156 on a
shared 24-core machine. It excludes painting, and browser throttling is not a real
Chromebook. In the same slowed browser, the Parley and Vello build took 308 ms for its first
drawing of 200 short labels. Two other runs stayed within 0.7 ms of the table, and took 308 and 339 ms for the labels. Source: [ui-model/](ui-model/), run with `bench.sh`.

Two rules keep it fast. Pointer moves are combined to one event per frame, as Ditherette's
colour picker already does. Focus, scroll position, caret and unfinished text live in the
runtime, matched by `key`, so a rebuild never disturbs them.

## In Sugu

### A slider bound to state

```sugu
import std::ui

struct Layer { id: Int  name: String  strength: Int }
struct App { layers: Array<Layer> }

fn setStrength(app: &mut App, id: Int, value: Int) {
    for layer in &mut app.layers {
        if layer.id == id { layer.strength = value }
    }
}

fn view(app: &App) -> ui::View<App> {
    let rows: Array<ui::View<App>> = []
    for layer in &app.layers {
        Array#push(&mut rows, ui#slider(
            key: layer.id,
            label: layer.name,
            value: layer.strength,
            min: 0,
            max: 100,
            change: setStrength,
            with: layer.id,
        ))
    }
    return ui#column(children: rows)
}
```

**The handler rule.** A handler receives the state, then the `with` data if the control has
any, then the control's new value if it produces one. The compiler checks the function against the
control. `with` accepts copyable data only.

### A panel from a plugin

```sugu
import std::ui
import ditherette::plugin

struct Grain { amount: Int }

fn setAmount(grain: &mut Grain, value: Int) { grain.amount = value }
fn reset(grain: &mut Grain) { grain.amount = 20 }

fn panel(grain: &Grain) -> ui::View<Grain> {
    return ui#column(children: [
        ui#slider(label: "Amount", value: grain.amount, min: 0, max: 100, change: setAmount),
        ui#button(label: "Reset", click: reset),
    ])
}

fn register(host: &mut plugin::Host) {
    plugin#panel(&mut host, title: "Grain", state: Grain(amount: 20), view: panel)
}
```

The plugin code is the same in the same process, another process or a web view. Only data crosses:

- **Out:** differences in the tree. Function names stay inside the plugin; the host sees an element number.
- **In:** the element number and its new value.

The host checks and draws the tree. A hostile plugin cannot send HTML, styles,
web addresses or code. The host:

- clips the panel to its slot, and shows the plugin's name outside it;
- caps elements, depth, text length and updates per second;
- refuses password fields and focus changes outside the panel;
- moves the slider thumb at once, without waiting for the plugin, so a slow plugin cannot freeze the app.

A plugin can still show misleading text inside its own panel. Drawing rules cannot stop that; moderation has to.

### Controls over a GPU canvas

```sugu
fn panBy(app: &mut App, move: ui::Drag) {
    app.pan.x = app.pan.x + move.dx
    app.pan.y = app.pan.y + move.dy
}

fn editor(app: &App) -> ui::View<App> {
    return ui#stack(children: [
        ui#gpu(
            label: "Preview",
            image: app.previewId,
            offset: app.pan,
            zoom: app.zoom,
            drag: panBy,
            wheel: zoomAt,
        ),
        ui#handle(label: "Crop, top left", at: app.crop.topLeft, drag: moveCropCorner),
        ui#row(align: ui::Align::BottomEnd, children: [
            ui#slider(label: "Zoom", value: app.zoom, min: 10, max: 800, change: setZoom),
        ]),
    ])
}
```

This assumes `App` also has the preview, pan, zoom and crop fields. `previewId` is a checked
number, not the texture. Textures are move-only in the ownership proposal, and a view must stay copyable.

## Verdict on variable capture

**Not necessary, so the ownership proposal can stand.** Ditherette is a fair test: about 151
of its 239 event handlers are inline functions, and many use a loop variable or a value from the
component around them. They sort into four groups:

| Ditherette today | Without capture |
| --- | --- |
| `() => removeTag(tag)` | `click: removeTag, with: tag` |
| `(event) => setCropField('x', …)` | `change: setCropField, with: CropField::X` |
| Drag start position kept in a local variable | The drag event carries start, current and change |
| `() => onchange(removeColumn(curve, column))` | **Clumsy.** Compute the result into `with` |

The last group is reusable components: the component computes something, then calls whatever
function its user supplied. Without capture it needs a small struct and one more function:

```sugu
struct Step { id: Int  value: Int }

fn applyStep(app: &mut App, step: Step) {
    setStrength(&mut app, step.id, step.value)
}

// ui#button(label: "+", click: applyStep, with: Step(id: layer.id, value: layer.strength + 1))
```

Blood shows that messages do not avoid this. It sends message values instead of calling
functions, and [its toggle still needs a separate closure version][blood-toggle] to send more than the new value.

If this proves tiresome in real components, allow a function to capture **copies of plain data only**.
That is shorthand for `with`. It holds no borrows or resources, and the state
still arrives as an argument. The ownership decision should leave room for it, and need not include it.

**What the language must have first:** function names as values, a built-in generic `View<S>`,
and the handler rule. A published component library also needs user-written generics, which are
[behind a gate](../bootstrap-language.md#what-first-what-later) today.

## Contract for one editable text control

`ui#field(label, value, input, commit, purpose, multiline, disabled, readOnly, error)`

**Who owns what.** The app owns `value`. While the field has focus, the runtime owns the draft,
selection, composition and undo history.

| Event | When | Carries |
| --- | --- | --- |
| `focus`, `blur` | Focus enters or leaves | Nothing |
| `input` | The draft changed, including during composition | Text, and whether composition is active |
| `commit` | Enter in a single-line field, or blur after a change | Text |
| `select` | Selection or caret moved | Start and end |

**Rules on every platform**

1. A composition ends with exactly one `input` marked as not composing, even if it was cancelled.
2. Enter, Escape and arrows used by the IME never reach the app or trigger `commit`. App shortcuts pause during composition.
3. If the app sets a new `value` during composition, it is applied when composition ends. Setting the text the field already shows changes nothing, so the caret does not jump.
4. Positions are UTF-8 byte offsets on character boundaries. Browsers, Apple, Windows and Android count in UTF-16, so the runtime converts.
5. The caret never stops inside a visible character. Arrow keys move visually in mixed-direction text. The base direction comes from the first strongly directional character unless set.
6. Copy, cut and paste go through the platform. The app cannot read the clipboard without a user action.
7. Blur during composition commits what is shown, then sends `input`, `commit` and `blur` in that order.
8. A disabled field takes no focus. A read-only field allows focus, selection and copying.

**Accessibility on every platform**

- Exposes role, label, value, description, error, disabled, read-only, multiline, selection, and caret position on screen.
- Accepts focus, set value, set selection and insert text from assistive technology. These follow the same path as typing and send the same events.
- `label` is required, and the compiler rejects a field without one.
- A password field exposes its length, never its text.
- An `error` is announced once, when it appears.

**Differences per platform**

| Platform | Typing goes through | Accessibility goes through | What differs or is missing |
| --- | --- | --- | --- |
| Web | A real `input` or `textarea` | The browser | Event order varies between browsers, so the runtime reorders it. Spellcheck and autofill are the browser's. [EditContext][bcd-edit] is Chromium only, so it is not used. |
| Windows | The older [IMM interface][winit-win], through winit | UI Automation, through AccessKit | winit does not use the newer [Text Services Framework][tsf]. The touch keyboard and emoji panel need checking. |
| macOS | [NSTextInputClient][nstic], through winit | NSAccessibility, through AccessKit | System text shortcuts and the accent popup need checking. |
| Linux, Wayland | [text-input-v3][wl], through winit | AT-SPI, through AccessKit | Depends on the compositor and on IBus or Fcitx. |
| Linux, X11 | XIM, through winit | AT-SPI, through AccessKit | Enabling IME [stops dead-key reporting][winit-ime] during composition. |
| iOS | A native field placed over the drawn one, using [UITextInput][uiti] | UIKit, for that field | winit cannot do this. Selection handles, autocorrect and menus are Apple's. |
| Android | A native `EditText` placed over the drawn one, using [InputConnection][ic] | Android's, for that field | winit cannot do this. Keyboards often compose ordinary Latin words, so `composing` is usual. |

On phones the native field exists only while editing. It uses the drawn field's font, size and
position, and small shifts in text are accepted.

**Acceptance cases:** Japanese conversion, cancelled Korean composition, a dead-key accent, an emoji made of several code
points, mixed Hebrew and English, paste during composition, a value set by the app while typing, and
editing by VoiceOver, NVDA, Orca and TalkBack.

## Strongest argument against this

A system web view gives one implementation, with typing, accessibility and text already
finished. Drawing natively means building all of that again to gain a more
native app, and keeping the two in step for good. If the web view version is good enough, the native version may never pay for itself.

That is why the DOM version comes first. It turns the native version into a decision
based on measurements: memory, startup, pen and drag latency, and the preview's frame rate on real
devices. If the web view passes, stop there.

## Verified and inferred

**Verified**

- What each project says about itself, at the linked commits and pages, and winit's phone and web gaps in its source.
- Download sizes, the Parley and Vello build size, and the timings above.
- Ditherette's controls. The handler counts come from a text search, so they are approximate.

**Inferred**

- That the DOM and native versions can satisfy one contract. Nothing was built.
- That 20 elements are enough for the app.
- That a native field can sit over a drawn one without visible jumps. Blood does this on Android; I did not run it.
- Behaviour on a real Chromebook, phone or screen reader. None was tested.
- Whether the Linux system web view can run the GPU preview. I found no source for it.

## Decisions for Mia

1. **DOM on web and drawn on native, or DOM everywhere for good?** I recommend the first, with a checkpoint after the DOM version works.
2. **May the first desktop and mobile releases run inside the system web view?** I recommend yes. It gets the app out sooner, and it falls short of the "native on every platform" goal until the drawn version replaces it.
3. **Handlers with `with` data and no captured variables?** I recommend yes, leaving room for copies of plain data later.
4. **May text look slightly different on each platform?** The recommendation depends on yes.

[app]: https://github.com/mia-cx/ditherette/tree/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/routes/components
[plane]: https://github.com/mia-cx/ditherette/blob/bccea9729e2070c570d4a6716bcd6ee73f8ffedf/src/routes/components/ColorPlanePicker.svelte
[fl-a11y]: https://docs.flutter.dev/ui/accessibility/web-accessibility
[fl-faq]: https://docs.flutter.dev/platform-integration/web/faq
[fl-text]: https://github.com/flutter/flutter/blob/8e160c2756649f0cabd414c858c0d5ee4c30888d/engine/src/flutter/lib/web_ui/lib/src/engine/text_editing/text_editing.dart
[cmp-change]: https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0aca617ea51bcdfe012e9214681f17a8/CHANGELOG.md
[cmp-ios]: https://github.com/JetBrains/kotlin-multiplatform-dev-docs/blob/d6459904bae9929642b87dedb9185a1455b8f5d3/topics/compose/ios/compose-ios-text-input.md
[cmp-stab]: https://kotlinlang.org/docs/multiplatform/supported-platforms.html
[slint-web]: https://github.com/slint-ui/slint/blob/0c4b6630a1abcab419ed8b15348ac2f20266b414/docs/astro/src/content/docs/guide/platforms/web.mdx
[slint-a11y]: https://github.com/slint-ui/slint/blob/0c4b6630a1abcab419ed8b15348ac2f20266b414/docs/development/window-backend-integration.md#L250
[blitz]: https://github.com/DioxusLabs/blitz/blob/b439e7440eabbc74e69a6ec311c3311ba12943ee/README.md
[dioxus]: https://github.com/DioxusLabs/dioxus/blob/6fb42d6b6444db1606b198111ce5cc4eb26fb058/README.md
[gpui-a11y]: https://github.com/zed-industries/gpui/blob/8033604e6b36262fd4548998ff5d0091d824ff37/crates/gpui/src/window/a11y.rs
[gpui-ime]: https://github.com/zed-industries/gpui/blob/8033604e6b36262fd4548998ff5d0091d824ff37/crates/gpui_platform_web/src/ime_mirror.rs
[makepad]: https://github.com/makepad/makepad/blob/15cf31c3a0f67f762acf7c382b8322554b6415d3/platform/src/os/web/web.js#L1294-L1296
[av-a11y]: https://github.com/AvaloniaUI/avalonia-docs/blob/bcad93ee5f1e93bcaa22dcdb9baea5fa14c13e22/docs/app-development/accessibility.md#L268-L279
[av-text]: https://docs.avaloniaui.net/docs/input-interaction/text-input
[av-wasm]: https://avaloniaui.net/avalonia/wasm
[rn]: https://github.com/react/react-native-website/blob/ae08c875ac4b67f602f567205060fdfff919d3a1/website/architecture/render-pipeline.md
[blood-linux]: https://github.com/anomalyco/blood/blob/45b62828a401f8212979a4601bed8e02d251b146/pkg/ui/AGENTS.md#L142
[blood-toggle]: https://github.com/anomalyco/blood/blob/45b62828a401f8212979a4601bed8e02d251b146/pkg/ui/AGENTS.md#L141
[blood-android]: https://github.com/anomalyco/blood/blob/45b62828a401f8212979a4601bed8e02d251b146/pkg/ui/android/README.md
[tauri]: https://github.com/tauri-apps/tauri-docs/blob/v2/src/content/docs/reference/webview-versions.md
[mobile]: https://github.com/mia-cx/sugu/blob/research/mobile-plugins/docs/research/mobile-plugins.md
[gpu]: https://github.com/mia-cx/sugu/blob/research/gpu-execution/docs/research/gpu-execution.md#ownership-and-dispatch
[taffy]: https://github.com/DioxusLabs/taffy/blob/6552ae5054ca75803adb724dccb2df611c01de94/README.md
[hic]: https://github.com/WICG/html-in-canvas/blob/dc97a5982adc7df0e09ac96323198abc21d485f0/README.md
[bcd]: https://github.com/mdn/browser-compat-data/blob/ce49519efbe89cd13594acc5bef59bec2e48a550/api/CanvasRenderingContext2D.json
[bcd-gpu]: https://github.com/mdn/browser-compat-data/blob/ce49519efbe89cd13594acc5bef59bec2e48a550/api/GPU.json
[bcd-edit]: https://github.com/mdn/browser-compat-data/blob/ce49519efbe89cd13594acc5bef59bec2e48a550/api/EditContext.json
[winit]: https://github.com/rust-windowing/winit/blob/3bb3fa2dc18eb589812903a0e84d69d49cf4c449/FEATURES.md
[winit-ios]: https://github.com/rust-windowing/winit/blob/3bb3fa2dc18eb589812903a0e84d69d49cf4c449/winit-uikit/src/view.rs#L341-L360
[winit-android]: https://github.com/rust-windowing/winit/blob/3bb3fa2dc18eb589812903a0e84d69d49cf4c449/winit-android/src/event_loop.rs#L1062-L1092
[winit-web]: https://github.com/rust-windowing/winit/blob/3bb3fa2dc18eb589812903a0e84d69d49cf4c449/winit-web/src/window.rs#L318-L324
[winit-win]: https://github.com/rust-windowing/winit/blob/3bb3fa2dc18eb589812903a0e84d69d49cf4c449/winit-win32/src/ime.rs
[winit-ime]: https://github.com/rust-windowing/winit/blob/3bb3fa2dc18eb589812903a0e84d69d49cf4c449/winit-core/src/window.rs#L1406-L1412
[parley]: https://github.com/linebender/parley/blob/71276646bfad017dbb4302c2a4cf2fe3914abfcc/parley/README.md
[accesskit]: https://github.com/AccessKit/accesskit/blob/e3d1bcfb7e71853f182666d8bd9d8c4cdc0bad63/README.md
[vello]: https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/README.md
[vello-gpu]: https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_gpu/README.md#current-state
[tsf]: https://learn.microsoft.com/en-us/windows/win32/tsf/text-services-framework
[nstic]: https://developer.apple.com/documentation/appkit/nstextinputclient
[uiti]: https://developer.apple.com/documentation/uikit/uitextinput
[ic]: https://developer.android.com/reference/android/view/inputmethod/InputConnection
[wl]: https://wayland.app/protocols/text-input-unstable-v3
