All three are gone, thank you! Now two things that people ask for.

**A limit.** A session can have a `limit`, the most characters that a message can have. A mention
counts with the characters of its name, a newline counts too. What is selected makes room first
when something is put in its place.

- If typed or pasted things don't all fit, put in the longest beginning with which the message
  as it then stands is within the limit. A beginning is made of whole characters and mentions,
  and can be empty. What was selected is gone in any case.
- If a mention from `["mention", …]` doesn't fit, the message, the cursor and what is selected stay as
  they are. Like every action except `look` and `copy`, it still interrupts several `up` and `down`
  in a row.
- The text at the start is always within the limit.

**Double click.** `["double", row, column]` selects the word at that place, with the cursor at its
end. A word is everything around the place up to the next space, newline or mention on either
side. If there is no such word directly before or behind the place, select nothing and just go
to the place. If the click is on a mention, select that mention alone. It's on a mention if the
column is within its columns, no matter which half.
