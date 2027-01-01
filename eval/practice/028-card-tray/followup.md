People tick the wrong card and then can't get it back. Please add
`["undo"]`. It takes back the most recent tick that hasn't been taken back
yet: the card returns to its place in the tray and gets the focus, wherever
the focus was. Another undo takes back the tick before that, and so on, also
when the tray is empty.

Only ticks from this session can be taken back, not the cards in `done`. If
there are none left, undo does nothing. Moving around in between makes no
difference. The count at the end is what's ticked by then.

The sizes and the 3 seconds stay the same, with undo among the commands.
