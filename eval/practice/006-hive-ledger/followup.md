That works. Now, on a long round I often want to take back only the last part of an inspection,
not the whole thing. So I'd like to be able to leave marks:

- `["mark", word]` leaves a mark in the innermost inspection. Answer `"ok"`.
- `["back", word]` puts back everything that changed since the latest mark with that word, and
  answers `"ok"`. The inspection stays open. The mark stays too, so I can go back to it again,
  but all marks made after it are gone.

The same word can be used more than once. `back` only looks at marks of the innermost inspection.
When an inner inspection is closed, its marks go to the one around it, just like its changes.
When it is abandoned, they are gone. Without an inspection, both answer
`{"problem": "no inspection"}`, and if there is no mark with that word, `back` answers
`{"problem": "no such mark"}`.

A mark is not a change: an inspection with only marks in it is not a step. And if everything
that changed in an inspection was put back with `back`, it isn't one either.
