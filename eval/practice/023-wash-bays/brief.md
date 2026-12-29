## Dispatch fault • fleet wash

Last night a van pulled out. The driver logged a cancellation and the
next van was still sitting there long after a brush should have been
ready. We've also had arguments over whether the driver can cancel at
the exact tick a bay finishes. Please fix the replay. These are the
results the shift lead expects.

```json
{"wash":1,"rinse":1,"brushes":1,"delay":2,"until":3,"events":[[0,"arrive","A",1,1],[0,"arrive","B",2,1],[1,"cancel","A"]]}
```

```json
{"log":[[0,"queued","A"],[0,"queued","B"],[0,"start","W",1,"A",1],[1,"ready","A"],[1,"cancel","A"],[1,"cleaning",1],[3,"clean",1],[3,"start","W",1,"B",1]],"waiting":[],"transfer":[],"running":[["W",1,"B",1,5]],"down":[],"clean":[],"cleaning":[]}
```

```json
{"wash":1,"rinse":1,"brushes":1,"delay":1,"until":2,"events":[[0,"arrive","C",1,1],[2,"cancel","C"]]}
```

```json
{"log":[[0,"queued","C"],[0,"start","W",1,"C",1],[1,"ready","C"],[1,"start","R",1,"C",1],[2,"done","C"],[2,"cleaning",1],[2,"absent","C"]],"waiting":[],"transfer":[],"running":[],"down":[],"clean":[],"cleaning":[[1,3]]}
```

### Yard and clock

The input is a JSON object. `wash` and `rinse` are the numbers of W and R
bays, each 1–12. `brushes` is the number of brushes, 1–40. Number each
pool from 1. Initially every bay works and is empty, every brush is
clean and both queues are empty. `delay` is the cleaning time per brush,
1–50 ticks. All brushes can be cleaned at once.

Replay ticks from 0 through `until` inclusive (0–2,000). `events` lists
up to 200 events in nondecreasing tick order within that span. All
numbers are integers. Vehicle IDs are case-sensitive strings of 1–12
English letters or digits. Inputs have the stated shapes.

Return a JSON object. Its `log` is a list of rows in the order described
below. **Prefix every log row with the tick**. For example, a row
written below as `["clean", brush]` appears as `[tick,"clean",brush]`.

### At every tick, in this order

1. Finish cleaning brushes due now, lowest brush number first. Log
   `["clean", brush]` for each and make it available.
2. Finish rinses due now, lowest rinse bay first. Free the bay, log
   `["done", id]` and send that vehicle's brush to cleaning.
3. Finish washes due now, lowest wash bay first. Free the bay, log
   `["ready", id]` and append the vehicle **with its brush** to the
   transfer queue for rinsing.
4. Handle this tick's external events in list order.
5. Fill available rinse bays from the transfer queue, then available
   wash bays from the waiting queue. Both queues are first in, first
   out. Use working empty bays in increasing bay order. Starting a wash
   requires the lowest clean brush, which stays with the vehicle through
   the end of its rinse unless it leaves earlier. Stop admitting washes
   when no clean brush remains. Each start logs
   `["start", stage, bay, id, brush]` with stage `"R"` or `"W"`. A
   run of duration d started at tick t finishes at t + d.

Whenever a brush goes to cleaning, immediately append
`["cleaning", brush]` after that vehicle's departure row. It becomes
available exactly `delay` ticks later. A vehicle leaving without ever
starting a wash has no brush to clean.

### External events

- `[tick,"arrive",id,washTime,rinseTime]` gives durations of 1–50
  ticks each. Append to the waiting queue and log `["queued", id]`.
  For a previously admitted ID, even one that already left, log only
  `["duplicate", id]`.
- `[tick,"cancel",id]` removes a vehicle from either queue or either
  kind of bay. Log `["cancel", id]`, free any occupied bay and send any
  brush with that vehicle to cleaning. For an ID nowhere in the yard
  log only `["absent", id]`.
- `[tick,"down",stage,bay]` and `[tick,"up",stage,bay]` use a stage of
  `"W"` or `"R"` and a bay number from 0 to 99. A nonexistent bay logs
  only `["invalid", stage, bay]`. If already in the requested condition,
  log only `["unchanged", stage, bay]`. Otherwise change the condition
  and log `["down", stage, bay]` or `["up", stage, bay]`. If the bay
  goes down with a vehicle in it, that vehicle leaves immediately.
  Append `["failed", id]` and send its brush to cleaning.

An interrupted run never finishes later. Equipment changes affect no
queued vehicles directly. Never dispatch between events on the same tick.

### Remaining output fields

After dispatch on the last tick, include all six lists, even empty ones.

- `waiting` gives IDs still waiting for a wash, in queue order.
- `transfer` gives `[id, brush]` in rinse queue order.
- `running` gives `[stage, bay, id, brush, finishTick]` for occupied bays.
- `down` gives `[stage, bay]` for unavailable bays. Both bay lists
  put W before R and use increasing bay numbers within a stage.
- `clean` lists available brush numbers in increasing order.
- `cleaning` lists `[brush, availableTick]` by increasing brush number.

Keep finish and availability ticks even beyond the cutoff.
