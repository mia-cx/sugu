"""Reel mounts are shared. Each programme has its own playback heads."""

from dataclasses import dataclass


@dataclass
class Mount:
    slot: int
    users: int = 1


class Refused(Exception):
    """The operation had no side effects. Its caller owns cleanup."""


class Rack:
    def __init__(self, slots, heads):
        self.free_slots = set(range(1, slots + 1))
        self.free_heads = set(range(1, heads + 1))
        self.mounts = {}
        self.log = []

    def mount(self, reel, fault):
        """Take one claim on an existing reel or mount a new one."""
        if reel in self.mounts:
            mount = self.mounts[reel]
            mount.users += 1
            self.log.append(["share", reel, mount.slot])
            return
        if not self.free_slots:
            raise Refused("full", "mount")
        if fault:
            raise Refused("fault", "mount")

        slot = min(self.free_slots)
        self.free_slots.remove(slot)
        self.mounts[reel] = Mount(slot)
        self.log.append(["mount", reel, slot])

    def attach(self, reel, fault):
        """Attach a private head to an already claimed reel."""
        if not self.free_heads:
            raise Refused("full", "head")
        if fault:
            raise Refused("fault", "head")

        head = min(self.free_heads)
        self.free_heads.remove(head)
        self.log.append(["head", self.mounts[reel].slot, head])
        return head

    def cue(self, head, fault):
        """Position a head for one excerpt."""
        if fault:
            raise Refused("fault", "cue")
        self.log.append(["cue", head])

    def detach(self, head):
        """Release one private playback head."""
        self.free_heads.add(head)
        self.log.append(["drop", head])

    def release(self, reel):
        """Release a claim, ejecting the reel when the last user leaves."""
        mount = self.mounts[reel]
        mount.users -= 1
        if mount.users == 0:
            del self.mounts[reel]
            self.free_slots.add(mount.slot)
            self.log.append(["eject", mount.slot])
