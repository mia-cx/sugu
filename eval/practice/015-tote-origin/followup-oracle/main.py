"""Trace recalled serials through the laundry's packing run."""

from bisect import bisect_left


def merged(ranges):
    """Union of inclusive recall intervals in serial order."""
    result = []
    for low, high in sorted(ranges):
        if result and low <= result[-1][1] + 1:
            result[-1][1] = max(result[-1][1], high)
        else:
            result.append([low, high])
    return result


class Recall:
    def __init__(self, ranges):
        self.ranges = merged(ranges)
        self.ends = [high for low, high in self.ranges]

    def hits(self, first, last):
        """Return the count and the two outermost hits in feed order."""
        low, high = sorted((first, last))
        pos = bisect_left(self.ends, low)
        count = 0
        left = right = None
        while pos < len(self.ranges):
            start, end = self.ranges[pos]
            if start > high:
                break
            if left is None:
                left = max(low, start)
            right = min(high, end)
            count += right - max(low, start) + 1
            pos += 1
        if first > last:
            left, right = right, left
        return count, left, right


def segments(batches, totes):
    """Cut each feed run at tote boundaries without expanding its items."""
    deliveries = iter(totes)
    space = 0
    for source, first, last in batches:
        step = 1 if first <= last else -1
        remaining = abs(last - first) + 1
        while remaining:
            if not space:
                customer, space = next(deliveries)
            size = min(space, remaining)
            end = first + step * (size - 1)
            yield source, customer, first, end
            first = end + step
            remaining -= size
            space -= size


def solve(value):
    """Validate the run before publishing any source/customer totals."""
    batches = value["batches"]
    spans = sorted((min(a, b), max(a, b)) for _, a, b in batches)
    for previous, current in zip(spans, spans[1:]):
        if current[0] <= previous[1]:
            return {"error": "duplicate"}
    fed = sum(high - low + 1 for low, high in spans)
    packed = sum(size for _, size in value["totes"])
    if fed != packed:
        return {"error": "balance"}

    recall = Recall(value["recall"])
    waived = merged(value.get("cleared", []))
    if waived:
        ends = [b for a, b in waived]
        keep = []
        for low, high in recall.ranges:
            pos = bisect_left(ends, low)
            while pos < len(waived) and waived[pos][0] <= high:
                a, b = waived[pos]
                if low < a:
                    keep.append((low, a - 1))
                low = b + 1
                pos += 1
            if low <= high:
                keep.append((low, high))
        recall = Recall(keep)
    rows = {}
    for source, customer, first, last in segments(batches, value["totes"]):
        count, start, end = recall.hits(first, last)
        if not count:
            continue
        key = source, customer
        if key not in rows:
            rows[key] = [source, customer, 0, start, end]
        row = rows[key]
        row[2] += count
        row[4] = end
    return list(rows.values())
