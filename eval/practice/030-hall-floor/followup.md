# Staggered rows

Customers want the joints staggered, like bricks. A plan can now have a
`shift`, whole centimetres from 0 up to, but not including, the width of a
tile. In the 2nd, 4th, 6th row and so on, all tile lines that run north to
south lie `shift` further east than in the other rows. The count starts at the
north wall, so a cut first row is row 1. Every row is still filled from wall to
wall: where the shifted tiles leave room at the west wall, another tile goes in,
cut if need be.

This means that rows can have different numbers of tiles. Count the tiles of
each row from its own west end, and let a line of the sketch be as long as its
row. Everything else follows from the tiles as they lie. Without a `shift`, or
with 0, the plan stays as it is.
