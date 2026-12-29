The council has done it again: the price of water now changes in the middle of a bill. So
instead of a single number, `price` can also be a list of days and prices, in day order:

`"price": [[1, 180], [45, 210]]`

That means 180 pence for water used from day 1 on, and 210 from day 45 on. The first day in the
list is never later than the first entry of any plot. A plain number still works as it did.

A reading on day 31 is taken first thing in the morning, so a stretch from day 31 to day 61 is
the 30 days 31 to 60. When a price starts in the middle of a stretch, share that stretch's
litres out evenly over its days: the litres used before the new price starts are the stretch's
litres times the days before it, divided by all days of the stretch, rounded to the nearest
litre with halves going up. The rest comes after. If several prices start within one stretch,
work out "used before" like that for each of them, always counting from the start of the
stretch.

Unmeasured stretches are charged the same way. For that, each gets its share of the estimate:
go through them in day order and give each the estimate times the unmeasured days up to and
including that stretch, divided by all unmeasured days, rounded the same way, minus what
the earlier ones got.

The pence for water are still rounded once, on the plot's total. `litres`, `estimated` and the
standing charge don't change.
