# Open questions for Mia

Answer with a number and yes or no, or "yes to all". Claire recommends yes to each.

## 1. What stays out of plugins?

You asked for the whole Ditherette app to be made of Sugu plugins. The research
suggests making every image feature a plugin, and keeping six things in a fixed
core: loading plugins, the list of places plugins can add to, the document with
its undo history, running the image pipeline, windows with the preview, and
access to files and the network. Colour matching and colour conversion also stay
in the core, because two versions of them would give two different pictures.

**Accept that core?** Saying no means undo and the preview could be replaced by
plugins too, which risks losing work when one of them breaks.
[Research](https://github.com/mia-cx/sugu/blob/research/plugin-platform/docs/research/plugin-platform.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/18)

## 2. What happens when a document needs a plugin you don't have?

The app shows the last finished picture and waits for you to pick **Install** or
**Bypass**. It keeps the missing plugin's settings either way. The alternative is
to bypass it straight away, which changes the picture without asking.

**Wait and ask?**
[Ticket](https://github.com/mia-cx/sugu/issues/18)

## 3. How does code show what it touches?

A public function lists it: `needs {FileRead}`. Sugu works it out for private
functions. Permissions pass down to the functions it calls automatically, the
host app decides what each one allows, and `sugu check --permissions` shows
everything. Plugins cannot call Rust or C directly.

The catch: if a dependency starts reading files and your function already may, it
can read them too without your code changing. The check shows that. The
alternative is passing each permission by hand in every call.

**Use `needs`, passed down automatically?**
[Research](https://github.com/mia-cx/sugu/blob/research/permissions/docs/research/permissions.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/21)

## 4. Who owns a value?

`&photo` lets a function read it, `&mut photo` lets it change it, and `move photo`
hands it over. Ordinary data is copied. Pixel buffers and files cannot be copied
by accident. Replacing a value frees the old one straight away. The compiler warns
about large copies.

The catch: functions return whole values or an index, never a view into something
else. Whether functions can capture surrounding variables is decided after the UI
research.

**Go with this model?** A yes starts the memory test.
[Research](https://github.com/mia-cx/sugu/blob/research/ownership-signatures/docs/research/ownership-signatures.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/14)

## 5. Which platforms come first?

Linux and macOS, then web, then Windows, then mobile. Sugu already builds native
programs, but has no web output yet. The alternative is web first, which reaches
today's Ditherette users but leaves nothing usable until that output exists.

**Use this order?**
[Ticket](https://github.com/mia-cx/sugu/issues/12)

## 6. How do plugins run on Apple devices?

On iOS, plugins run as web code in a hidden web view, because Apple allows fast
downloaded code nowhere else. `DIRECTION.md` now says iOS runs interpreted, which
is much slower. The Mac app is a direct download, because the Mac App Store bans
plugin stores inside apps.

**Accept both?**
[Research](https://github.com/mia-cx/sugu/blob/research/mobile-plugins/docs/research/mobile-plugins.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/17)

## 7. May GPU effects differ very slightly between devices?

GPU plugin code is an ordinary Sugu function that works out one pixel. With whole
numbers it gives identical pixels on every device. That covers dithering, curves,
masks and resizing. Hue shifts and other colour-space work need decimals, which
GPUs round differently.

Allow decimals only in functions marked as approximate, so a colour channel may
be slightly different on another device. After palette matching, a pixel near the
border between two colours can then land on the other one. You already accepted
"visually similar" for GPU error diffusion in Ditherette in October. The
alternative is identical pixels always, with plugins like hue shift running only
on the CPU.

**Allow effects marked as approximate?**
[Research](https://github.com/mia-cx/sugu/blob/research/gpu-execution/docs/research/gpu-execution.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/16)
