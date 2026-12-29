We rent the observatory camera in 15-minute blocks. The committee
has voted for a different tariff in the dark hours. Please change all
the amounts we give people, including when they bring the camera back
early.

A desk session comes in as JSON with these fields.

- `start` is the proposed start for the whole session, on one observing
  night from 18:00 to 06:00 the following morning, both endpoints allowed.
- `rate` is the price per block at 18:00 before applying any changes.
  `minimum` is the minimum for a nonempty booking. All prices are whole
  cents from 0 to 10,000.
- `changes` lists up to 100 `[time, price]` pairs on that night. A new
  rate applies from that time until the next change in night order.
  The list may be unsorted. At equal times the last entry in the list
  wins, even at 18:00.
- `commands` lists up to 200 `[action, end]` pairs in desk order. All
  times use two-digit hours and minutes on a valid 24-hour clock,
  `HH:MM`. Both lists can be empty.

Charge for the minutes from start up to but excluding end. Make blocks
from the booking start, charging every started block at the rate in
force on its first minute. A rate change does not cut a block short.
Apply the minimum once to the total, even for a zero rate. Zero minutes
always cost zero.

Return a JSON list of amounts in cents or error strings, one per command.
Start without a booking. Use these rules in order and leave everything
unchanged on any error.

1. For every action, return `"time"` if end is outside the night or
   earlier than start in night order.
2. `"quote"` returns the full price to that end without changing anything.
3. After a successful return every remaining action except quote gives
   `"closed"`, subject to the time check.
4. `"book"` sets the end and charges the full price, or gives `"booked"`
   if already booked. Even a zero-minute booking is a booking.
5. The remaining actions give `"unbooked"` without a booking.
   `"extend"` requires a strictly later end than currently booked or
   gives `"short"`. Set the new end and charge only the increase.
   `"return"` gives `"late"` beyond the booked end. Otherwise close
   the booking and report the refund, total paid minus the price for
   the actual duration.

```json
{"start":"23:50","rate":30,"minimum":50,"changes":[["00:00",80]],"commands":[["quote","00:05"],["book","00:06"],["extend","00:20"],["return","00:05"]]}
```

```json
[50,110,0,60]
```

```json
{"start":"23:50","rate":30,"minimum":50,"changes":[],"commands":[["extend","00:01"],["book","00:00"],["return","00:01"],["return","23:50"],["book","00:02"],["quote","00:01"]]}
```

```json
["unbooked",50,"late",50,"closed",50]
```
