"""Days with up to 50,000 events on which most jobs have to wait."""


def generate(case_id):
    seed = len(case_id)

    def pick(size):
        nonlocal seed
        seed = seed * 48271 % 2147483647
        return seed // 7 % size

    people = {"long-day": 3000, "long-day-few-people": 3, "long-day-old-jobs": 400}[case_id]
    kinds = ("plain", "plain", "color", "large")
    printers = [
        {"name": f"p{i}", "kinds": [("plain", "color", "large"), ("plain",), ("large", "plain")][i % 3], "pace": 1 + i % 4}
        for i in range(30)
    ]
    events, time, jobs = [], 0, 0
    while len(events) < 49_900:
        time += pick(2)
        turn = pick(100)
        if turn < 88:
            jobs += 1
            events.append([time, "submit", jobs, f"u{pick(people)}", 1 + pick(40), kinds[pick(4)]])
        elif turn < 93:
            events.append([time, "rush", 1 + pick(jobs + 1)])
        elif turn < 97:
            events.append([time, "cancel", 1 + pick(jobs + 1)])
        elif turn < 98:
            events.append([time, "jam", f"p{pick(30)}"])
        else:
            events.append([time, "clear", f"p{pick(30)}"])
    events += [[time, "clear", f"p{i}"] for i in range(30)]
    return {
        "printers": printers,
        "most_pages": 39,
        "most_waiting": 50_000,
        "at_once": 2 if people > 30 else 5,
        "patience": 5000 if case_id == "long-day-old-jobs" else 1_000_000,
        "events": events,
        "ask": [1 + pick(jobs) for _ in range(50)],
    }
