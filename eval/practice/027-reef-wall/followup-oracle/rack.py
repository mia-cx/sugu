"""Open each camera once and share its relay with the other cameras on it."""

from dataclasses import dataclass


@dataclass
class Connection:
    handle: int
    users: int = 1


class Rack:
    """Track physical connections, including those held by a pending cue."""

    def __init__(self, value):
        self.routes = dict(value["routes"])
        self.limit = value["slots"]
        self.failures = set(value["fail"])
        self.serial = 0
        self.log = []
        self.links = {}
        self.feeds = {}

    def open(self, name, parent=0):
        """A failed request consumes its number but creates no connection."""
        self.serial += 1
        if self.serial in self.failures:
            self.log.append(["fail", self.serial, name, parent])
            return None
        self.log.append(["open", self.serial, name, parent])
        return Connection(self.serial)

    def close(self, connection):
        self.log.append(["close", connection.handle])

    def link(self, relay):
        if relay in self.links:
            connection = self.links[relay]
            connection.users += 1
            return connection
        connection = self.open(relay)
        if connection:
            self.links[relay] = connection
        return connection

    def unlink(self, relay):
        connection = self.links[relay]
        connection.users -= 1
        if connection.users == 0:
            self.close(connection)
            del self.links[relay]

    def connect(self, camera, relay):
        """Reserve a slot, then try the relay and its child in order."""
        if len(self.feeds) == self.limit:
            return None, "full"
        parent = self.link(relay)
        if not parent:
            return None, "relay"
        feed = self.open(camera, parent.handle)
        if not feed:
            self.unlink(relay)
            return None, "camera"
        return feed, None

    def acquire(self, camera):
        if camera in self.feeds:
            self.feeds[camera].users += 1
            return None
        feed, error = self.connect(camera, self.routes[camera])
        if error:
            return error
        self.feeds[camera] = feed
        return None

    def release(self, camera):
        feed = self.feeds[camera]
        feed.users -= 1
        if feed.users == 0:
            self.close(feed)
            del self.feeds[camera]
            self.unlink(self.routes[camera])

    def acquire_view(self, cameras):
        """Keep all of the new view, or undo just this attempt."""
        acquired = []
        for camera in cameras:
            error = self.acquire(camera)
            if error:
                self.release_view(acquired)
                return error
            acquired.append(camera)
        return None

    def release_view(self, cameras):
        for camera in reversed(cameras):
            self.release(camera)

    def route(self, camera, relay):
        """Switch the one physical feed behind every appearance of this camera."""
        original = self.routes[camera]
        if original == relay:
            return "ok"
        if camera in self.feeds:
            new, error = self.connect(camera, relay)
            if error:
                return error
            old = self.feeds[camera]
            new.users = old.users
            self.feeds[camera] = new
            self.close(old)
            self.unlink(original)
        self.routes[camera] = relay
        return "ok"
