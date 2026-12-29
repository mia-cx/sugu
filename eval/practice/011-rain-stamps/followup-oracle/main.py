"""Decide which stamps can be reissued at the rain desk."""


def solve(value):
    """Return eligible serials in print order or the first rejected scan."""
    rides = dict(value["stamps"])
    states = dict.fromkeys(rides, "unused")
    for number, (action, serial) in enumerate(value["scans"], 1):
        if serial not in states:
            return {"scan": number, "reason": "unknown"}
        before = states[serial]
        if before == "credited":
            return {"scan": number, "reason": "credited"}
        if action == "credit":
            states[serial] = "credited"
        elif action == "board" and before == "unused":
            states[serial] = "aboard"
        elif action == "finish" and before == "aboard":
            states[serial] = "finished"
        else:
            return {"scan": number, "reason": "order"}

    for serial in value.get("rescued", []):
        if states.get(serial) == "aboard":
            states[serial] = "finished"
    closed = set(value["closed"])
    return [
        serial for serial, ride in value["stamps"]
        if ride in closed and states[serial] in ("unused", "aboard")
    ]
