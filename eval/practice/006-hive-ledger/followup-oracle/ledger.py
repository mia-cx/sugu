"""Which frame hangs where, with everything needed to take changes back."""


class Problem(Exception):
    """A command that can't be done."""


class Ledger:
    """Hives, the finished steps, and the changes of inspections that are still open.

    A change is (frame, spot before, spot after). A spot is (hive, index), or None for a frame
    that hangs nowhere.
    """

    def __init__(self, hives, room):
        self.hives = {name: list(frames) for name, frames in hives.items()}
        self.room = room
        self.next_number = max((f for frames in hives.values() for f in frames), default=0) + 1
        self.done, self.undone = [], []
        self.inspections = []
        self.marks = []  # for each open inspection, a list of (word, number of changes so far)

    # Changing frames

    def find(self, frame):
        for hive, frames in self.hives.items():
            if frame in frames:
                return hive, frames.index(frame)
        raise Problem("no such frame")

    def check_spot(self, hive, place, moving=None):
        if hive not in self.hives:
            raise Problem("no such hive")
        others = sum(frame != moving for frame in self.hives[hive])
        if others >= self.room:
            raise Problem("hive full")
        if not 1 <= place <= others + 1:
            raise Problem("no such place")
        return hive, place - 1

    def add(self, hive, place):
        frame = self.next_number
        self.change(frame, None, self.check_spot(hive, place))
        return frame

    def move(self, frame, hive, place):
        self.change(frame, self.find(frame), self.check_spot(hive, place, moving=frame))

    def melt(self, frame):
        self.change(frame, self.find(frame), None)

    def change(self, frame, before, after):
        if before == after:
            return
        self.apply(frame, before, after)
        if self.inspections:
            self.inspections[-1].append((frame, before, after))
        else:
            self.finish_step([(frame, before, after)])

    def apply(self, frame, before, after):
        if before:
            self.hives[before[0]].pop(before[1])
        else:
            self.next_number = max(self.next_number, frame + 1)
        if after:
            self.hives[after[0]].insert(after[1], frame)

    def take_back(self, changes):
        """Undo changes, the latest first, because each spot is only right at its own moment."""
        for frame, before, after in reversed(changes):
            if after:
                self.hives[after[0]].pop(after[1])
            if before:
                self.hives[before[0]].insert(before[1], frame)
            else:
                self.next_number = frame

    # Steps and inspections

    def finish_step(self, changes):
        if changes:
            self.done.append(changes)
            self.undone.clear()

    def open(self):
        self.inspections.append([])
        self.marks.append([])

    def require_inspection(self):
        if not self.inspections:
            raise Problem("no inspection")

    def close(self):
        self.require_inspection()
        changes, marks = self.inspections.pop(), self.marks.pop()
        if self.inspections:
            offset = len(self.inspections[-1])
            self.marks[-1].extend((word, offset + count) for word, count in marks)
            self.inspections[-1].extend(changes)
        else:
            self.finish_step(changes)

    def abandon(self):
        self.require_inspection()
        self.marks.pop()
        self.take_back(self.inspections.pop())

    def mark(self, word):
        self.require_inspection()
        self.marks[-1].append((word, len(self.inspections[-1])))

    def back(self, word):
        self.require_inspection()
        marks, changes = self.marks[-1], self.inspections[-1]
        at = max((i for i, mark in enumerate(marks) if mark[0] == word), default=None)
        if at is None:
            raise Problem("no such mark")
        count = marks[at][1]
        self.take_back(changes[count:])
        del changes[count:], marks[at + 1:]

    def undo(self):
        if self.inspections:
            raise Problem("inspection open")
        if not self.done:
            raise Problem("nothing to undo")
        step = self.done.pop()
        self.take_back(step)
        self.undone.append(step)

    def redo(self):
        if self.inspections:
            raise Problem("inspection open")
        if not self.undone:
            raise Problem("nothing to redo")
        step = self.undone.pop()
        for change in step:
            self.apply(*change)
        self.done.append(step)

    def show(self):
        return {name: list(frames) for name, frames in self.hives.items()}
