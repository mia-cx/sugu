# Downloaded plugins on iOS and Android

> **Status:** Research for [issue 17](https://github.com/mia-cx/sugu/issues/17), 2026-12-29.
> Every policy page was read on that date. Speeds were measured on a Linux
> desktop, not on a phone. This is a reading of the published rules, not legal advice.

**Conclusion.** Yes, with one condition: on iOS, plugin CPU code has to run inside
the system web view (`WKWebView`), as JavaScript or WebAssembly generated from
Sugu. That is the only place an iOS app gets a JIT compiler for downloaded code.
An interpreter in the app is allowed too, but on the desktop test it took 2 to 23
seconds for one 4096 by 4096 error diffusion that native code finishes in 0.1 to
0.5 seconds. Android allows both a JIT and the web view. Downloaded native code is
ruled out on both stores.

The larger risk on iOS is review, not speed. Apple allows plug-ins in one rule and
restricts catalogues of them in another.

## What the rules say

### Apple App Store

[App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), last updated 2026-10-16.

| Rule | Text | Effect on plugins |
| --- | --- | --- |
| 2.5.2 | "Apps should be self-contained in their bundles, and may not […] download, install, or execute code which introduces or changes features or functionality of the app, including other apps." | The general ban. Plugins need the 4.7 exception. |
| 4.7 | "Apps may offer certain software that is not embedded in the binary, specifically HTML5 and JavaScript mini apps and mini games, streaming games, chatbots, and plug-ins." | Plug-ins are named as allowed. "You are responsible for all such software offered in your app." |
| 4.7.1 | The software must follow the privacy rules, "include a method for filtering objectionable material, a mechanism to report content […] and the ability to block abusive users", and follow 3.1 for digital goods. | The plugin catalogue needs reporting and blocking. Paid plugins fall under Apple's payment rules. |
| 4.7.2 | "Your app may not extend or expose native platform APIs or technologies to the software without prior permission from Apple." | Plugins see Sugu's own image API, never UIKit or Metal. |
| 4.7.3 | No sharing "data or privacy permissions to any individual software […] without explicit user consent in each instance." | Consent is per plugin. |
| 4.7.4 | "You must provide an index of software and metadata available in your app. It must include universal links that lead to all of the software offered in your app." | Every plugin has a public page and link. |
| 4.7.5 | Users must be able to "identify software that exceeds the app's age rating". | Each plugin declares an age rating. |
| 3.2.2(i) | Unacceptable: "Creating an interface for displaying third-party apps, extensions, or plug-ins similar to the App Store or as a general-interest collection." | Conflicts with the index 4.7.4 requires. A catalogue limited to this editor's own plugins is the defensible form. |
| 2.5.19 | "Don't include any hidden, dormant, or undocumented features in your app". | Tell App Review about the plugin system. |

Recent changes:

- [2025-11-13](https://developer.apple.com/news/?id=ey6d8onl): 4.7 "Clarifies that HTML5 and JavaScript mini apps and mini games are in scope". 4.7.2 and 4.7.5 were clarified the same day.
- [2026-10-16](https://developer.apple.com/news/?id=92th7e5i): 2.5.19 was added. Apple's [explanation](https://developer.apple.com/news/?id=vvzx6cul) targets "adding features or functionality that weren't included in the version of the app that was submitted to App Review".

### Apple Developer Program License Agreement

[Agreement](https://developer.apple.com/support/terms/apple-developer-program-license-agreement/), last updated 2026-10-29.

- **3.3.1(B):** "an Application may not download or install executable code. Interpreted code may be downloaded to an Application but only so long as such code: (a) does not change the primary purpose of the Application […] (b) does not bypass signing, sandbox, or other security features of the OS; and (c) for Applications distributed on the App Store, does not create a store or storefront for other Applications."
- **3.3.1(C):** "Without Apple's prior written approval or as permitted under Section 3.3.9(A) (In-App Purchase API), an Application may not provide, unlock or enable additional features or functionality through distribution mechanisms other than the App Store". Read alone, this covers a plugin catalogue as well.
- **3.3.1(D), Mac App Store only:** apps may not include a "software store, distribution channel or other mechanism for software delivery within such Applications (e.g., an audio application may not include an audio filter plug-in store within the Application)". An image-filter catalogue is the same thing.

The [Mini Apps Partner Program](https://developer.apple.com/programs/mini-apps-partner/)
defines mini apps as code "written in HTML5 or JavaScript, or another language
approved by Apple". None of these documents mentions WebAssembly or shaders.

### EU and Japan

- **Other marketplaces and web distribution (EU):** apps still pass [notarization](https://developer.apple.com/support/dma-and-apps-in-the-eu/). The guidelines page marks 2.5.2, 4.7, 4.7.2, 4.7.3 and 4.7.5 as applying there. It does not mark 3.2.2, 4.7.1 or 4.7.4, so the catalogue conflict goes away but the code rules stay.
- **Browser engines:** Apple grants JIT to alternative engines in the [EU](https://developer.apple.com/support/alternative-browser-engines/) and [Japan](https://developer.apple.com/support/alternative-browser-engines-jp). The embedded version is for in-app browsing, which "doesn't include content embedded within or only obtainable via the app". An image editor does not qualify.

### Google Play

[Device and Network Abuse](https://support.google.com/googleplay/android-developer/answer/16559646?hl=en). The page shows no date.

> "an app may not download executable code (such as dex, JAR, .so files) from a source other than Google Play. This restriction does not apply to code that runs in a virtual machine or an interpreter where either provides indirect access to Android APIs (such as JavaScript in a webview or browser)."

> "Apps or third-party code, like SDKs, with interpreted languages (JavaScript, Python, Lua, etc.) loaded at run time (for example, not packaged with the app) must not allow potential violations of Google Play policies."

The policy also lists as a violation a web view with an added JavaScript interface
that loads untrusted web content or unverified URLs. Load plugins from verified
local packages.

## Apps that already do this

| App | What it loads | How it fits |
| --- | --- | --- |
| Obsidian, [iOS](https://apps.apple.com/us/app/obsidian-connected-notes/id1557175442) and [Android](https://play.google.com/store/apps/details?id=md.obsidian) | JavaScript [community plugins](https://github.com/obsidianmd/obsidian-help/blob/master/en/Extending%20Obsidian/Community%20plugins.md), browsed and installed in the app | Runs in a [web view](https://github.com/obsidianmd/obsidian-developer-docs/blob/main/en/Plugins/Getting%20started/Mobile%20development.md). Plugins are [off by default](https://github.com/obsidianmd/obsidian-help/blob/master/en/Extending%20Obsidian/Plugin%20security.md), and each version is scanned. The closest precedent for Ditherette. |
| Roblox | Luau scripts | Its docs list [native code generation](https://create.roblox.com/docs/luau/native-code-gen) for "server-side scripts and client-side scripts on Android devices". iOS is not listed. |
| [a-Shell](https://apps.apple.com/us/app/a-shell/id1473805438), iOS | C compiled to WebAssembly on the device | Release notes name a WebAssembly interpreter, WasmKit, "about as fast as wasm3". A programming tool, so a different case under 2.5.2. |
| [Scriptable](https://apps.apple.com/us/app/scriptable/id1405459188), iOS | JavaScript the user writes | Automation tool. |
| [Shader Editor](https://play.google.com/store/apps/details?id=de.markusfisch.android.shadereditor), Android | GLSL the user writes, compiled on the device | Precedent for runtime shaders, not for downloaded ones. |

Enforcement is uneven. Apple [removed the app builder Anything](https://www.macrumors.com/2026/03/30/apple-pulls-vibe-coding-app/)
under 2.5.2 on 2026-03-26 and it was back by 2026-04-03. In November it
[removed 19 apps](https://9to5mac.com/2026/11/02/ai-apps-with-hidden-sexual-and-violent-deepfake-features-made-it-into-the-app-store/)
whose developers "changed the website the app pulls its content from" after approval.
How Obsidian's plugin browser was approved is not public.

## Ways to run plugin code

"Unclear" means no published rule settles it.

| Method | iOS App Store | Android, Google Play | Web |
| --- | --- | --- | --- |
| Sugu interpreter in the app | Allowed under 3.3.1(B) and 4.7 | Allowed | Allowed |
| WebAssembly interpreter in the app | Allowed on the same reading; WebAssembly is not named | Allowed | No reason to |
| JavaScript in the system web view | Allowed, with JIT. The language Apple names. | Allowed, with JIT. The example Google names. | Allowed, with JIT |
| WebAssembly in the system web view | Technically works, with JIT. Policy likely the same as JavaScript, but not named. | Allowed, with JIT | Allowed, with JIT |
| JavaScriptCore inside the app process | Allowed, without JIT | Not a system component | Not applicable |
| [JavaScriptEngine](https://developer.android.com/develop/ui/views/layout/webapps/jsengine) sandbox | Not available | Allowed. Separate process, optional WebAssembly support. | Not applicable |
| JIT in the app process | Disallowed outside browser engines | Allowed: Android's security policy [grants it](https://android.googlesource.com/platform/system/sepolicy/+/refs/heads/main/private/app.te) for "WebView and other application-specific JIT compilers" | The browser does it |
| Downloaded native code | Disallowed | Disallowed | Not applicable |
| Native plugins compiled into the app | Allowed. Each new plugin needs an app release. | Allowed, same cost | Allowed |
| Native plugins shipped as separate apps | Not available: the ExtensionFoundation setting that accepts [extensions from any app](https://developer.apple.com/documentation/extensionfoundation/appextensionpoint/scope/restriction/none) is listed for macOS only | Possible as separate Play apps; not studied | Not applicable |
| Downloaded shader source, native GPU API | Unclear. Metal [compiles source at runtime](https://developer.apple.com/documentation/metal/mtldevice/makelibrary(source:options:)), but no rule says whether a shader is "executable code". 4.7.2 may also apply. | Unclear, lower risk. Shaders are not in the listed file types. | Allowed |
| Downloaded WGSL through WebGPU in the web view | Works from [iOS 26](https://webkit.org/blog/17333/webkit-features-in-safari-26-0/). Better covered than native Metal, because it arrives as JavaScript content. | [Listed](https://github.com/mdn/browser-compat-data/blob/main/api/GPU.json) from Chrome 121 | Allowed |

Two limits on the iOS web view:

- **Lockdown Mode** turns off both the JIT and WebAssembly in [WebKit's source](https://github.com/WebKit/WebKit/blob/main/Source/JavaScriptCore/runtime/Options.cpp). JavaScript still runs, interpreted. A plugin shipped only as WebAssembly fails there.
- **Memory:** one [iPhone Air test](https://github.com/gagarinyury/wkwebview-jit-bench) saw the web view process killed at 2 GB. A 4096 by 4096 RGBA image is 64 MB per copy.

On macOS, an app distributed outside the Mac App Store can use the
[JIT entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.allow-jit).

## Speed

**Desktop figures, not phone figures.** AMD Ryzen 9 7950X virtual machine with 24
cores, Linux 6.12, one thread. The machine was shared: load average was 8.7 before
the run and 6.3 after. Each figure is the median of three runs of
Floyd-Steinberg on a 4096 by 4096 RGBA image. "Two levels" rounds each channel to
0 or 255. "16 colours" searches a palette for every pixel. Interpreters ran 256 of
the 4096 rows and are scaled up; their ratio uses a native run of the same height.
All engines produced identical pixels.

| Engine | Two levels | 16 colours | Slower than native |
| --- | ---: | ---: | ---: |
| Native, Clang `-O2` | 0.12 s | 0.47 s | 1× |
| Native, GCC `-O2` | 0.20 s | 0.54 s | 1.6×, 1.2× |
| WebAssembly JIT, JavaScriptCore | 0.10 s | 0.45 s | 0.8×, 1.0× |
| WebAssembly JIT, wasmtime 51 | 0.13 s | 0.48 s | 1.0× |
| WebAssembly JIT, V8 | 0.21 s | 0.85 s | 1.7×, 1.8× |
| JavaScript JIT, JavaScriptCore | 0.24 s | 0.78 s | 1.9×, 1.7× |
| JavaScript JIT, V8 | 0.34 s | 0.95 s | 2.7×, 2.0× |
| WebAssembly interpreter, wasmi 2.0.6 | 1.8 s | 6.7 s | 16×, 14× |
| WebAssembly interpreter, wasm3 0.9.2 | 2.7 s | 9.3 s | 24×, 20× |
| WebAssembly interpreter, wasmtime Pulley | 4.0 s | 15.0 s | 35×, 31× |
| WebAssembly interpreter, JavaScriptCore without JIT | 4.7 s | 23.1 s | 41×, 48× |
| JavaScript interpreter, JavaScriptCore without JIT | 9.1 s | 27.7 s | 80×, 58× |

- V8 matches the others (0.12 s and 0.53 s) when its quick first-pass compiler is disabled. The likely cause is that the whole image is one call, so the optimized version never takes over. Calling a plugin once per band of rows should avoid it; that is untested.
- **Sugu today:** a one-channel diffusion loop with no arrays took 70 to 74 ns per pixel in the typed-IR interpreter and 2.1 ns through the C backend, about 33× slower, process start included. Three channels at that rate is already 3.5 seconds for a full image, before any memory access.
- The C kernel does not check for overflow. Sugu does, so generated code will be somewhat slower than the JIT rows. Not measured.

**On a phone.** Nothing here was run on one. The iPhone Air test above (A19 Pro,
iOS 27.0.1) reports a native interpreter at 6.6× slower than compiled code, and a
WebAssembly hot loop in `WKWebView` at about 87% of compiled speed. It is a
third-party repository with a toy instruction set, so it supports the direction of
the result, not the exact numbers.

Source and driver: [mobile-plugins/](mobile-plugins/). Run it with `bench.sh`.

## What remains per platform

| Platform | CPU plugins | GPU plugins | Fallback |
| --- | --- | --- | --- |
| iOS | Generated JavaScript or WebAssembly in a hidden `WKWebView` | WGSL in the same web view | Interpreter at preview size |
| Android | The same web view path, or an in-app JIT later | WGSL in the web view, or native shaders | Interpreter |
| Web | Generated JavaScript or WebAssembly | WGSL | JavaScript |
| macOS outside the Mac App Store, Windows, Linux | JIT, or WebAssembly through an embedded runtime | Any | Interpreter |
| Mac App Store | An in-app plugin catalogue is disallowed | Same | Built-in plugins only |

## What this means for the plugin format

These are recommendations drawn from the findings above.

1. **Publish portable code, never machine code.** Ship Sugu source or typed IR. The app, or the catalogue's server, generates JavaScript and WebAssembly from it. JavaScript must always be available: it is the language Apple names, and it survives Lockdown Mode.
2. **Prefer data over code.** Floyd-Steinberg, Atkinson and similar modes differ only in their weights and palette. A plugin that supplies those as data runs in the app's own native loop, at full speed, and carries no downloaded code at all.
3. **Pass whole bands of rows.** A plugin receives flat pixel buffers and carries its error rows between calls. No host call per pixel. This also gives progress and cancellation.
4. **Require a preview size.** At 1024 by 1024 the interpreter has a sixteenth of the work: 0.1 to 0.4 seconds with wasmi on the desktop.
5. **Put review data in the manifest:** age rating, permissions, a public link, author, and a content hash. The app also needs reporting, blocking and a remote off switch.
6. **Expose only Sugu's image API to plugins.** No platform APIs.

The Sugu interpreter remains the reference and the fallback. It does not need to be
the fast path on iOS.

## Not settled

- Whether App Review accepts an in-app catalogue of Sugu plugins. Only a submission, or a question to Apple, answers it.
- Whether "HTML5 and JavaScript" in 4.7 limits plug-ins too, or only mini apps and games. The 2025-11-13 note suggests the second.
- Real phone speeds, heat, and the cost of copying a 64 MB image into and out of the web view.
