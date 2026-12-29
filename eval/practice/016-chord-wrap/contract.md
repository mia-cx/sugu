# What the starter does

The starter reads the page width, groups lines into headings, verses and refrains, numbers the
verses of each song, and wraps every line between words with its own indentation. All of that
stays, and songs without chords must come out unchanged.

It knows nothing about chords. A chord in brackets is ordinary text to it: it is printed where it
was typed and counts towards the width of the row.

The starter fails exactly these cases:

```text
fails = ["example-chords", "chord-inside-a-word", "chord-after-a-word", "chord-in-the-first-column", "chord-in-a-pause", "above-accents", "above-wrapped-rows", "above-with-a-two-digit-number", "pulled-apart-inside-a-word", "two-pulls-at-one-spot", "pulled-apart-between-words", "touching-is-too-close", "one-space-is-enough", "two-chords-on-one-letter", "spaces-before-hyphens-later", "pause-chords-in-a-row", "pause-chord-then-close-word", "chord-sticks-out-at-the-edge", "pulled-apart-past-the-edge", "no-need-to-keep-away-on-a-new-row", "pause-chord-at-the-edge", "single-word-too-wide", "text-may-be-wider-than-chords", "only-chords-with-a-number", "chordless-rows-between", "brackets-that-are-text", "chord-in-a-heading", "strange-chord-names"]
```
