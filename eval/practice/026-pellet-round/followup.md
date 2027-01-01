# Misread meters

The driver sometimes reads the meter wrong and only tells me days later, when
the round is over and paid. I need one more event:

**`["correct", round, house, kg]`** says what that house really got, 0 to
10,000 kg. The house always has an account. Work out the whole round's bills
again as if the right weight had been written down at the drop. That can
change the rate or the shares of the trip for everybody on that round. A round
that was called off keeps its own rules: the rate of its holds, and no trip.
Charge or refund each house the difference. As before, credit may go below
zero.

Answer with a list of `[house, difference]` in driving order, only for houses
whose bill changed. More to pay is positive, a refund is negative. A round can
be corrected any number of times, each time starting from the bills as they
stand by then.

Leave the yard's figure alone, because we have counted the pellets there since.
For the same reason, don't check the weight against what the tanker carried.

If there never was such a round, or only a refused load, answer `"no round"`.
Otherwise, if it is still under way, answer `"running"`. Otherwise, if the
house wasn't on that round, or the round was called off before its drop,
answer `"no stop"`. A house with a drop of 0 kg can be corrected. These words
change nothing either. Drop, finish and call off still answer `"no round"` for
a round that is over.
