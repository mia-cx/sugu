"""Control live pictures and previews in the aquarium galleries."""

from dataclasses import dataclass, field

from rack import Rack


@dataclass
class Screen:
    live: list = field(default_factory=list)
    preview: list = field(default_factory=list)

    def cue(self, rack, cameras):
        """Build a replacement while the operator can still see the old view."""
        if any(camera not in rack.routes for camera in cameras):
            return "unknown"
        if len(set(cameras)) != len(cameras):
            return "duplicate"

        error = rack.acquire_view(cameras)
        if error:
            return error
        rack.release_view(self.preview)
        self.preview = cameras
        return "ok"

    def take(self, rack):
        """Transfer all the preview's references to the public screen."""
        if not self.preview:
            return "empty"
        rack.release_view(self.live)
        self.live = self.preview
        self.preview = []
        return "ok"

    def clear(self, rack, side):
        if side == "live":
            rack.release_view(self.live)
            self.live = []
        else:
            rack.release_view(self.preview)
            self.preview = []
        return "ok"

    def cut(self, rack, relay):
        """Keep the other tiles in their original order on both sides."""
        def remove(view):
            lost = []
            kept = []
            for camera in view:
                if rack.routes[camera] == relay:
                    lost.append(camera)
                else:
                    kept.append(camera)
            rack.release_view(lost)
            return kept

        self.live = remove(self.live)
        self.preview = remove(self.preview)

    def snapshot(self):
        return {"live": self.live, "preview": self.preview}


class Gallery:
    def __init__(self, value):
        self.rack = Rack(value)
        self.screens = {name: Screen() for name in value["screens"]}

    def apply(self, event):
        action, name, *args = event
        if action == "route":
            return self.rack.route(name, args[0])
        if action == "cut":
            for screen in self.screens.values():
                screen.cut(self.rack, name)
            return "ok"

        screen = self.screens[name]
        if action == "cue":
            return screen.cue(self.rack, args[0])
        if action == "take":
            return screen.take(self.rack)
        return screen.clear(self.rack, args[0])

    def end(self, results):
        """Save the operator's last views before powering down in screen order."""
        views = {
            name: screen.snapshot()
            for name, screen in self.screens.items()
        }
        for screen in self.screens.values():
            screen.clear(self.rack, "live")
            screen.clear(self.rack, "preview")
        return {
            "results": results,
            "views": views,
            "log": self.rack.log,
        }


def solve(value):
    """Replay the operator's commands from a cold start through shutdown."""
    gallery = Gallery(value)
    results = [gallery.apply(event) for event in value["events"]]
    return gallery.end(results)
