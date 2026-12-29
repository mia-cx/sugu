Hi! You know the little program that works out the water bills for the allotments. It has
always assumed that a plot keeps its water meter, and this year the council is replacing them,
so I need it to cope with a swap in the middle of a bill. Everything it does now for plots
without a swap has to stay exactly as it is.

What goes in today looks like this. The price is in pence for 1000 litres, `standing` is pence
per day, and a reading is the day and what the meter showed, in litres:

```json
{
  "price": 200,
  "standing": 3,
  "plots": [
    {"plot": "7b", "digits": 4, "readings": [[1, 9800], [31, 150], [61, 1400]]}
  ]
}
```

```json
[{"plot": "7b", "litres": 1600, "pence": 500}]
```

(That meter has 4 digits, so it went past 9999 and started again at 0. Water is charged on the
plot's total, rounded to the nearest penny with halves going up, and the standing charge runs
from the first day in the list to the last.)

From now on there can also be swaps in `readings`, in day order with the rest:

`{"day": 31, "old": 4210, "new": 6, "digits": 5}`

`old` is what the old meter showed when it came off, `new` is what the new one showed when it
went on, and `digits` is how many digits the new one has. A plot can have more than one swap,
and a swap can be the very first or the very last thing in the list. It counts as a reading of
the old meter and a reading of the new one, both on that day. (If the swap comes first, `old`
belongs to the last bill. If it comes last, `new` belongs to the next.)

The annoying part: some of the old meters had seized up, and then `old` is `null`. Nobody knows
what was used between the last entry before that swap and the swap itself, so that stretch has
to be estimated. Take the plot's average per day over all the stretches of this bill that
*were* measured, and charge that for the days that weren't. If a plot has several unmeasured
stretches, add up their days first and round the estimate once, to the nearest litre with
halves going up. The estimate is part of `litres`, and I want to see it separately too, so
those plots get one more field, `estimated`. Plots where nothing had to be estimated don't get
that field.

```json
{
  "price": 200,
  "standing": 3,
  "plots": [
    {"plot": "7b", "digits": 4, "readings": [
      [1, 9000], [11, 9500], {"day": 16, "old": null, "new": 0, "digits": 5}, [36, 1300]
    ]},
    {"plot": "12", "digits": 4, "readings": [
      [1, 100], {"day": 21, "old": null, "new": 3, "digits": 5}
    ]}
  ]
}
```

```json
[
  {"plot": "7b", "litres": 2100, "pence": 525, "estimated": 300},
  {"plot": "12", "problem": "nothing to estimate from"}
]
```

(7b used 1800 litres in the 30 days we know about, so 60 a day, and 5 days are missing.)

If there is something to estimate but no measured stretch at all, say so as for plot 12. The
message for a list with fewer than two entries stays what it is.

For your information: days go up strictly and all fall within one year, meters have 4 to 6
digits, no meter goes round more than once between two entries, prices are at most 500, and no
plot uses more than 2,000,000 litres in one bill.
