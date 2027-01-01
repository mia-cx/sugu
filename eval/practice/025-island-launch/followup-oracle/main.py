"""Board whole parties on successive crossings."""

MAX_PARTY = 12
PASS_LIMIT = 2


def solve(value):
    """Report each party's crossing, keeping its place across sailings."""
    parties = value["parties"]
    result = [0 if 1 <= size <= MAX_PARTY else -1 for size in parties]
    passed = [0] * len(parties)

    away = value.get("away")
    for trip, seats in enumerate(value["seats"], 1):
        absent = set(away[trip - 1]) if away else set()
        skipped = []
        for i, size in enumerate(parties):
            if result[i] != 0 or i + 1 in absent:
                continue
            if size > seats:
                if passed[i] == PASS_LIMIT:
                    break
                skipped.append(i)
                continue

            result[i] = trip
            seats -= size
            for earlier in skipped:
                passed[earlier] += 1
            if not seats or any(passed[j] == PASS_LIMIT for j in skipped):
                break
    return result
