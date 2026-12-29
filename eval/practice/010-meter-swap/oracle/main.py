"""Water bills for the allotments."""


def round_half_up(amount, unit):
    return (2 * amount + unit) // (2 * unit)


def stretches(readings, digits):
    """Yield (days, litres) between entries. Litres are None where the old meter was stuck."""
    opened = None
    for entry in readings:
        swap = isinstance(entry, dict)
        day, shown = (entry["day"], entry["old"]) if swap else entry
        if opened:
            start, before = opened
            yield day - start, None if shown is None else (shown - before) % 10**digits
        if swap:
            shown, digits = entry["new"], entry["digits"]
        opened = day, shown


def bill(plot, price, standing):
    name = {"plot": plot["plot"]}
    if len(plot["readings"]) < 2:
        return name | {"problem": "not enough readings"}
    parts = list(stretches(plot["readings"], plot["digits"]))
    litres = sum(used for _, used in parts if used is not None)
    days = sum(length for length, _ in parts)
    measured = sum(length for length, used in parts if used is not None)
    if not measured:
        return name | {"problem": "nothing to estimate from"}
    estimated = round_half_up(litres * (days - measured), measured)
    litres += estimated
    result = name | {"litres": litres, "pence": round_half_up(litres * price, 1000) + days * standing}
    return result | {"estimated": estimated} if measured < days else result


def solve(request):
    return [bill(plot, request["price"], request["standing"]) for plot in request["plots"]]
