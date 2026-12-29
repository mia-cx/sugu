# Depot recall report

A dye lot failed inspection. For each laundry and customer involved,
we need the number of recalled pieces sent out, plus the first and last
affected serials that went down the belt for that pair. The belt crew
sometimes feeds a stack from the other end.

The input is a JSON object with three lists in this format.

- `batches` holds `[laundry, first, last]` in feed order. Feed every
  serial from first to last **inclusive**, counting down when first
  exceeds last. Batches follow one another without gaps on the belt.
- `totes` holds `[customer, quantity]` in packing order. Each takes the
  next quantity of pieces off the belt, whether recalled or safe. A
  tote may split a batch or span several batches.
- `recall` holds `[low, high]` serial ranges in any order, both ends
  included, low at most high. An item in any number of ranges counts
  once. Ignore serials outside the shipment.

A repeated serial anywhere in the feed gives `{"error":"duplicate"}`.
Check that first. If total tote capacity differs from the number of
pieces on the belt, return `{"error":"balance"}`. Neither error should
produce a partial report.

Otherwise return a JSON list of
`[laundry, customer, count, firstAffected, lastAffected]` rows. Combine
all occurrences of each pair. Include only pairs with a hit, ordered
by their first hit on the belt. The endpoint serials are also in belt
order.

```json
{"batches":[["P",8,5],["Q",1,3],["P",20,21]],"totes":[["A",2],["B",3],["A",4]],"recall":[[3,7],[20,20]]}
```

```json
[["P","A",2,7,20],["P","B",2,6,5],["Q","A",1,3,3]]
```

```json
{"batches":[["P",9,7]],"totes":[["D",2]],"recall":[]}
```

```json
{"error":"balance"}
```

Each list has 0 to 36,000 entries. Names are case-sensitive strings of
1–12 English letters or digits. Serials and quantities are integers from
1 through 1,800,000,000. The sum of the quantities and the sum of the
batch lengths each fit that upper bound. Even a full depot report must
finish in **3 seconds** once the input is in memory.
