## Errata desk, proof 42

We got "ocean mist, bay fog" back from the press. Both slips were
about the mist. This is what the proof should look like.

```json
{"page":"sea mist, sea fog","slips":[["sea",""," mist","ocean"],["sea",""," mist","bay"]]}
```

```json
{"page":"ocean mist, sea fog","results":[1,"taken"]}
```

We need to keep processing the rest of the bundle, including when
someone has quoted text that only exists in a correction.

```json
{"page":"lead type","slips":[["type","","","letters"],["lead","","","hot"],["hot","","","new"]]}
```

```json
{"page":"hot letters","results":[6,1,"absent"]}
```

The input is a JSON object with `page` (0–500 characters) and `slips`
(0–100 entries). Each slip has four strings
`[quote, left, right, replacement]`, each 0–80 characters. Everything
is printable ASCII including spaces. Compare literally, including case.

Work in slip order against the **original** page. Return
`{"page": revisedText, "results": [...]}` with one result per slip in
that order. Here's the desk rule we use on paper.

1. An empty quote gives `"blank"`. Look for every occurrence of the
   quote, including overlapping ones. No occurrences gives `"absent"`.
2. From each occurrence count how many consecutive characters of the
   left note agree with the page going backwards from the quote. Start
   at the last character of the note and the character immediately
   before the quote. Do the same forwards on the right, starting at
   the first character of the right note and the first character after
   the quote. Stop each count at a mismatch or either edge.
3. Prefer the largest sum of those counts, then the largest smaller
   count of the two. If still tied return `"tie"`.
4. If any character of that winning quote belongs to an earlier
   accepted quote, return `"taken"`. The notes themselves reserve
   nothing. Otherwise accept the slip and return the quote's starting
   position, counting from 1. Even an unchanged replacement claims
   its quote.

Only accepted slips affect the page. Substitute their replacements at
those original spans, leaving everything else intact. An empty
replacement deletes the quote.
