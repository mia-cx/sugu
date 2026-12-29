"""A booth can keep playing one programme while another is prepared."""

from dataclasses import dataclass, field

from rack import Refused


@dataclass
class Programme:
    reels: list[str]
    cued: int = 0
    heads: dict[str, int | None] = field(default_factory=dict)

    def step(self, rack, fault):
        """Advance one operation. An attached head serves every repeat."""
        reel = self.reels[self.cued]
        if reel not in self.heads:
            rack.mount(reel, fault)
            self.heads[reel] = None
        elif self.heads[reel] is None:
            self.heads[reel] = rack.attach(reel, fault)
        else:
            rack.cue(self.heads[reel], fault)
            self.cued += 1

    def complete(self):
        return self.cued == len(self.reels)

    def close(self, rack):
        """Undo acquisitions in reverse order, including a half-built pair."""
        for reel, head in reversed(self.heads.items()):
            if head is not None:
                rack.detach(head)
            rack.release(reel)


class Booth:
    def __init__(self, name, rack):
        self.name = name
        self.rack = rack
        self.live = None
        self.pending = None

    def begin(self, reels):
        """Stage a replacement without disturbing playback."""
        if self.pending:
            self.rack.log.append(["busy"])
            return
        self.pending = Programme(reels)
        self.rack.log.append(["begin"])

    def step(self, fault):
        if not self.pending:
            self.rack.log.append(["idle"])
            return
        try:
            self.pending.step(self.rack, fault)
        except Refused as error:
            self.rack.log.append(list(error.args))
            self.discard()
            return
        if self.pending.complete():
            self.publish()

    def publish(self):
        """Keep old heads alive until the replacement has been cued."""
        previous = self.live
        self.live = self.pending
        self.pending = None
        self.rack.log.append(["live", self.name])
        if previous:
            previous.close(self.rack)

    def discard(self):
        self.pending.close(self.rack)
        self.pending = None

    def cancel(self):
        if not self.pending:
            self.rack.log.append(["idle"])
            return
        self.rack.log.append(["cancel"])
        self.discard()

    def stop(self):
        """Playback and preparation have separate stop buttons."""
        if not self.live:
            self.rack.log.append(["silent"])
            return
        self.rack.log.append(["stop"])
        self.live.close(self.rack)
        self.live = None

    def empty(self):
        return not self.live and not self.pending

    def report(self):
        """Summarise the programme on air and progress through the next one."""
        playing = self.live.reels if self.live else []
        progress = self.pending.cued if self.pending else None
        return [self.name, playing, progress]
