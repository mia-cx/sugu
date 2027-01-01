# A reading from the type drawer

We keep proof strips of old type. I'd like to find a pencilled reading
on each strip even when the printer used a single piece of type for
two letters. Right now searching for `oe` misses `œ`, and the other way
round. We still need the positions on the original strip so we can
underline the right bits.

The JSON input has a `reading` string of up to 60 Unicode scalar values
and `strips`, a list of up to 50 strings of up to 200 scalar values each.
Any of these can be empty. A decomposed vowel with a mark counts as two
positions in the source.

## What we can read

A letter is one piece of type. We accept just these forms.

- English A through Z in either case.
- `áéíóúäëïöü` and `ÁÉÍÓÚÄËÏÖÜ`. We also accept the corresponding
  plain vowel immediately followed by one combining acute (U+0301)
  or diaeresis (U+0308). That pair is one piece, equivalent to the
  precomposed form. A mark anywhere else, including a second one on
  a vowel, is an error.
- `æÆœŒßẞ`. Keep each as one piece on the strip.

Ignore ASCII spaces and hyphens between pieces or at either end.
The reading can also use `?` for any one whole piece. Anything else
is an error, including `?` on a strip.

## Finding a match

Ignore case, keep accents distinct and allow `æ` for `ae`, `œ` for `oe`
and `ß` for `ss` on either side. Each run of known letters in the
reading must match consecutive whole pieces on the strip. Compare the
two runs after expanding those three letters. A match can never start
or end inside a piece and a question mark can't share one with another
part of the reading.

Return the single JSON string `"invalid"` for a reading with any error,
or `"empty"` if it contains only ignored characters or nothing. Check
that even when there are no strips.

Otherwise return a JSON list in strip order. A strip with any error
gives `"damaged"` for that entire strip. For a good strip return every
matching span, including overlaps, in increasing start order, or an
empty list if none. Give each span as `[start, end]` in the original
string with positions counted from zero. Start at the first piece
and end just past the last, including its mark if present. Leave
outside spaces and hyphens out.

```json
{"reading":"oe?","strips":["Œil","O-Ea","œ","coeur"]}
```

```json
[[[0,2]],[[0,4]],[],[[1,4]]]
```

Here the first strip starts with a hyphen and a decomposed vowel.

```json
{"reading":"é","strips":["-éeÉ","E-́","æ",""]}
```

```json
[[[1,3],[4,5]],"damaged",[],[]]
```
