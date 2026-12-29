Next time there will be more than two of us, so `phones` can now have any number of lists, from
one to ten. Merge them all at once, by the same rules: what no phone changed stays. If all phones that
changed something came to the same result, that's it. If not, it's a conflict. `problems` has one
list for each phone.

And we've decided that one of us has the last word. If there is a field `host` with the number
of a phone, from 1, then in a conflict the plan of that phone counts, if that phone changed it. If
it didn't, the plan from the start counts as before. Either way it stays in `conflicts`.

When there are too many at a table, whoever the host has put there or left there must be the last
to lose their seat: first go through those who don't sit at that table in the host's plan, in
the usual order, then through the others, in the usual order. A party counts as sitting there if
all of its guests do. Without a `host`, it's as before.

When the guests of a party aren't at the same place after merging, that rule stays, with or
without a host.
