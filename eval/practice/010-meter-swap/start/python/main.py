"""Water bills for the allotments."""


def round_half_up(amount, unit):
    return (2 * amount + unit) // (2 * unit)


def litres_used(readings, digits):
    """Add up the use between readings. A lower reading means the meter went round."""
    total = 0
    for (_, before), (_, after) in zip(readings, readings[1:]):
        total += (after - before) % 10**digits
    return total


def bill(plot, price, standing):
    readings = plot["readings"]
    if len(readings) < 2:
        return {"plot": plot["plot"], "problem": "not enough readings"}
    litres = litres_used(readings, plot["digits"])
    days = readings[-1][0] - readings[0][0]
    return {
        "plot": plot["plot"],
        "litres": litres,
        "pence": round_half_up(litres * price, 1000) + days * standing,
    }


def solve(request):
    return [bill(plot, request["price"], request["standing"]) for plot in request["plots"]]
