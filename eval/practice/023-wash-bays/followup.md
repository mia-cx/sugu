The relief dispatcher now sends `[tick,"rush",id]` when a vehicle is
needed urgently. Handle it in external event order. For an ID anywhere
in the yard log `["urgent",id]` and flag that vehicle for the rest of
its stay. Log only `["already",id]` if already flagged, or
`["absent",id]` if no longer here or never admitted. The tick prefix
still applies.

At each dispatch, take the earliest flagged vehicle in that queue,
then the next flagged one, before taking any regular vehicles. Use
order of joining that queue, regardless of when flags were set.
Don't interrupt runs. The flag carries through the wash to the rinse.
Keep both snapshot queues in their actual arrival order and leave
the output fields as they are.
