# Touring exhibition • object on two crate cards after Undo

The night registrar undid a packing slip and now the same object is
listed in two crates. One team says their crate was never touched.
Another has a seal listed against the wrong crate. Please repair the
register. We need to be able to take back a slip without losing the
other teams' work.

Here is a short reproduction with the answer we need.

```json
{"crates":[["A",1,["a"]],["B",1,[]],["C",1,[]],["D",1,[]]],"commands":[["pack",[["A","B",["a"]]]],["pack",[["B","C",["a"]]]],["pack",[["C","D",["a"]]]],["undo",1],["cards"],["route","a"]]}
```

```json
["ok","ok","ok",[1,2,3],[["A",["a"],null],["B",[],null],["C",[],null],["D",[],null]],[[0,"A"]]]
```

## The register

The JSON input gives `crates` and `commands` as lists. Return a JSON list
of replies in command order, one reply per command. Number **all** commands
from 1, including rejected commands and enquiries.

Each initial crate is `[name, capacity, objects]` with the objects in
packing order. Crates start open. Initial names are unique, each object
appears exactly once and no crate exceeds capacity. Names, object IDs
and seal serials are case-sensitive strings of 1–12 English letters or
digits. They're separate sets, so crate A and seal A are unrelated.

There can be 0–40 crates, capacities of 1–50 objects and 0–200 commands.
Each packing slip has 1–40 rows with 1–50 object IDs each. Numbers are
integers. The input has the shapes and bounds described here.

## The slips

A successful pack, seal or open creates an active slip with its command
number and replies `"ok"`. On an error return the indicated string.
No part of a rejected command changes anything.

**Pack** `["pack", rows]`. Each row is `[source, destination, objects]`.
Check the rows in order against the cards at the start of the command.
For each row, use the first applicable error.

1. `"crate"` if either crate is unknown.
2. `"same"` if the names are the same.
3. `"sealed"` if either is sealed.
4. Check the objects in the listed order. For each, return `"twice"`
   if already listed on this slip, otherwise `"object"` if absent
   from the source.

Only after all rows pass, check for `"full"` if any **final** load exceeds
capacity. Move everything simultaneously. On each card keep the objects
that stay behind in their original order, then append arrivals in slip
order, including the order within each row. This exchange between two
full crates should still work.

```json
{"crates":[["B",1,["y"]],["A",1,["x"]]],"commands":[["pack",[["A","B",["x"]],["B","A",["y"]]]],["cards"],["route","y"]]}
```

```json
["ok",[["A",["y"],null],["B",["x"],null]],[[0,"B"],[1,"A"]]]
```

**Seal** `["seal", name, serial]`. Attach a reusable numbered seal.
Check in order for an unknown crate (`"crate"`), a crate already sealed
(`"sealed"`), an empty crate (`"empty"`), then a seal currently attached
elsewhere (`"used"`).

**Open** `["open", name, serial]`. Return `"crate"` for an unknown
crate or `"seal"` unless that exact seal is attached. Success returns
the seal to circulation.

## Taking back a slip

`["undo", n]`, with `n` from 1 to 999, returns `"inactive"` unless
command n is currently an active slip.

Withdraw that slip and all later active slips that depend on it. A slip
depends on any earlier slip involving a common crate or a common seal,
and on everything those earlier slips depended on. Pack involves every
source and destination on it, even when moving different objects. Both
seal and open involve the crate and the serial. Dependency only runs
forward in time. Keep all other active slips.

Reply with the numbers just withdrawn, in increasing order. The cards
and records must look exactly as if only the surviving slips happened,
in their original order with their original numbers. Undo itself creates
no slip. Previous replies stay as issued.

## Enquiries

- `["cards"]` returns all crates, including empty ones, as
  `[name, objects, serial]` rows in ascending ASCII name order, shorter
  prefix first. Use `null` for an open crate.
- `["route", object]` returns `[0, initialCrate]` followed by
  `[slipNumber, destination]` for every surviving transfer of that object,
  as a list in chronological order. An unknown object gives `[]`.
- `["seal-log", serial]` returns a list of
  `[slipNumber, "seal", crate]` or `[slipNumber, "open", crate]` rows
  for all surviving uses and releases of that serial, in chronological
  order. No records gives `[]`.
