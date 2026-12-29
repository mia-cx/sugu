Users report a bug in the undo history. With a limit of 3, they make four edits. Undo then takes back edit 3, edit 2 and edit 1, but never the latest one, edit 4. It should take back edits 4, 3 and 2, because a full history forgets its oldest step.

Fix it in `history`. Keep the public interface as it is.
