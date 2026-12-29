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

## 7. How do the two GPU modes work?

Mia proposed two modes: **Fast**, whatever is quickest on each device, and
**Safe**, with identical output everywhere. The details below are Claire's.

Plugin authors write one function and never think about modes. Sugu checks which
kind of numbers it uses:

| The effect uses | Fast | Safe |
| --- | --- | --- |
| Whole numbers: dithering, curves, masks, resizing | GPU | GPU, identical everywhere |
| Decimals: hue shifts, colour-space work | GPU, may differ slightly between devices | CPU, identical everywhere, slower |

Safe needs Sugu to bring its own maths functions, because devices also disagree
on things like sine and cube root.

The mode is saved with the document, and the preview and export always use the
same one, so the export matches what you saw. New documents start in Fast. Safe
is for when someone else has to get exactly the same pixels, and for tests. The
alternative is previewing in Fast and always exporting in Safe, but then a few
exported pixels can differ from the preview.

**Use these modes, saved per document, with Fast as the default?**
[Research](https://github.com/mia-cx/sugu/blob/research/gpu-execution/docs/research/gpu-execution.md)
· [Ticket](https://github.com/mia-cx/sugu/issues/16)
