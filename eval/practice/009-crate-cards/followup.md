Our registrar sometimes takes back the right slip and then finds out
the packing was fine. Please keep a receipt for each successful undo,
numbered with the command number of the undo itself.

`["reinstate", n]`, with n from 1 to 999, restores all the slips on
receipt n, once, in their original positions with their original numbers.
Return their numbers in increasing order. They are active again and the
enquiries and future undos must treat them that way. Reinstatement
itself creates no slip.

Return `"void"` and leave everything alone for a missing, already used
or spoiled receipt. A receipt spoils the moment a later successful
change involves any crate or seal on any of its withdrawn slips. This
includes other undos and reinstatements, which involve all the crates
and seals on the slips they withdraw or restore. Even undoing the later
change doesn't make the old receipt good again. Enquiries and rejected
commands have no effect on receipts.
