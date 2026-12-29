# Listening room dry run

We run a sound archive. A visitor in a booth can listen to one programme
while we prepare their next one. Our new desk has already told us twice
that a reel was free while someone was listening to it. Before we wire it
up, I want to replay an evening's commands and see exactly what the rack
ought to do. Treat all equipment as numbered items in the log.

## What goes in and comes out

The JSON input has four fields.

- `slots` and `heads` are integer capacities from 1 to 30. Slots for
  mounting reels and playback heads are separate pools, each numbered
  from 1 through its capacity. Always take the lowest free number.
- `commands` is a list of up to 500 commands in execution order. Each
  booth name and reel name is a string of 1–8 capital or lowercase
  English letters. Names are case-sensitive.
- `faults` is a list of distinct command positions, counted from 1 in
  that list of commands. It can be empty.

All commands have the shapes below. The desk starts empty. Return a
JSON list with one page per command. A page is a list of rows, in the
order they happen. Each row is an array. Include empty pages. Nothing
happens automatically after the last command.

## Preparing a programme

`["begin", booth, reels]` queues a programme at that booth and logs
`["begin"]`. The reels are a list of 1–20 names, one per excerpt in
listening order. If a programme is already in preparation there, log
only `["busy"]` and leave it alone. A live programme can keep playing.

`["step", booth]` without a preparation logs only `["idle"]`. Otherwise
perform **one** of the following operations for the first excerpt
still to be cued, taking the first one that is needed.

1. Claim the reel for this programme. If already mounted anywhere,
   take a share in that slot and log `["share", reel, slot]`. Otherwise
   mount it and log `["mount", reel, slot]`.
2. Attach a head to that slot and log `["head", slot, head]`. Each
   programme has its own head per distinct reel, even when replacing a
   programme in the same booth.
3. Cue this excerpt and log `["cue", head]`. Later excerpts from the
   same reel in this programme go straight to cue, even after intervening
   reels. Keep all claims and heads until the programme is released.

The last successful cue also puts the programme on air in the same step.
Append `["live", booth]`, then release the previously live programme,
if any. The new one is no longer in preparation.

If a new mount or head has no space, log `["full", "mount"]` or
`["full", "head"]` instead of doing it. Otherwise a command position
in `faults` makes a mount, head attachment or cue fail before it takes
effect. Log `["fault", operation]` with `"mount"`, `"head"` or `"cue"`.
Sharing always works, even with no free slots. Ignore faults on shares
and on anything other than these three operations.

After either kind of failure, immediately release and forget just that
preparation. Append the release rows to the same page. Keep playing
anything already live. Continue with the next command.

## Releasing equipment

Release distinct reels in reverse order of acquisition. For each reel,
return the head if attached, logging `["drop", head]`, then give up
the claim. Only the last claim leaving the reel logs `["eject", slot]`
and frees its slot. Include claims still waiting for a head. Forgetting a
programme that has acquired nothing needs no release rows.

- `["cancel", booth]` logs `["cancel"]` and releases the preparation
  alone. Without one, log only `["idle"]`.
- `["stop", booth]` logs `["stop"]` and releases the live programme
  alone. Without one, log only `["silent"]`.
- `["shutdown"]` cancels all preparations in booth name order, then
  stops all live programmes in booth name order. Use ascending ASCII
  order, shorter prefix first. Log `["cancel", booth]` or
  `["stop", booth]` immediately before each respective release.
  Skip absent programmes. A later command can start the desk again.

## Checking the desk

`["audit"]` changes nothing. Its page has one row per booth with a live
or preparing programme, in the same name order. Each row is
`[booth, liveReels, cued]`. Show the full live list including repeats,
or `[]` when silent. Show how many excerpts are cued in the preparation,
or `null` when there is no preparation.

## Two excerpts from the same reel

```json
{"slots":1,"heads":1,"faults":[],"commands":[["begin","A",["x","x"]],["step","A"],["step","A"],["step","A"],["audit"],["step","A"],["stop","A"]]}
```

```json
[[["begin"]],[["mount","x",1]],[["head",1,1]],[["cue",1]],[["A",[],1]],[["cue",1],["live","A"]],[["stop"],["drop",1],["eject",1]]]
```

## Cancelling with the second reel on the rack

```json
{"slots":2,"heads":2,"faults":[],"commands":[["begin","A",["x","y"]],["step","A"],["step","A"],["step","A"],["step","A"],["cancel","A"],["audit"]]}
```

```json
[[["begin"]],[["mount","x",1]],[["head",1,1]],[["cue",1]],[["mount","y",2]],[["cancel"],["eject",2],["drop",1],["eject",1]],[]]
```
