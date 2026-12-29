# One actor in the booth

We've started calling the actors in separately. In breath mode, once
there's a focus, **next** should look only for the actor of the focused
pickup. Take the first open row by that actor after the whole pickup,
skipping any number of other actors. Use the focus even when we extended
backwards across the cast. If there isn't another one, return `"end"`
and leave everything alone.

We still want next from an empty slate selection to take the first open
row. A click or extend can still take us to anyone. Leave line mode and
the way we group breaths as they are.
