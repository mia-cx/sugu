"""Water bills for the allotments."""


def round_half_up(amount, unit):
    return (2 * amount + unit) // (2 * unit)


def stretches(readings, digits):
    """Yield (start, end, litres). Litres are None where the old meter was stuck."""
    opened = None
    for entry in readings:
        swap = isinstance(entry, dict)
        day, shown = (entry["day"], entry["old"]) if swap else entry
        if opened:
            start, before = opened
            yield start, day, None if shown is None else (shown - before) % 10**digits
        if swap:
            shown, digits = entry["new"], entry["digits"]
        opened = day, shown


def share_out(parts, estimated, missing):
    """Replace each None by that stretch's share of the estimate."""
    days = given = 0
    for start, end, used in parts:
        if used is None:
            days += end - start
            used = round_half_up(estimated * days, missing) - given
            given += used
        yield start, end, used


def water_cost(parts, prices):
    """The cost in thousandths of a penny."""
    total = 0
    for start, end, used in parts:
        def used_before(day):
            return round_half_up(used * (min(max(day, start), end) - start), end - start)

        for i, (first, price) in enumerate(prices):
            until = prices[i + 1][0] if i + 1 < len(prices) else end
            total += price * (used_before(until) - used_before(first))
    return total


def bill(plot, prices, standing):
    name = {"plot": plot["plot"]}
    if len(plot["readings"]) < 2:
        return name | {"problem": "not enough readings"}
    parts = list(stretches(plot["readings"], plot["digits"]))
    litres = sum(used for _, _, used in parts if used is not None)
    days = sum(end - start for start, end, _ in parts)
    missing = sum(end - start for start, end, used in parts if used is None)
    if missing == days:
        return name | {"problem": "nothing to estimate from"}
    estimated = round_half_up(litres * missing, days - missing)
    cost = water_cost(share_out(parts, estimated, missing), prices)
    result = name | {"litres": litres + estimated, "pence": round_half_up(cost, 1000) + days * standing}
    return result | {"estimated": estimated} if missing else result


def solve(request):
    prices = request["price"]
    if not isinstance(prices, list):
        prices = [[0, prices]]
    return [bill(plot, prices, request["standing"]) for plot in request["plots"]]
