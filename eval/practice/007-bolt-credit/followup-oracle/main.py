"""Credit a return against one sale, in integer cents."""

CM_PER_METRE = 100
CUT = 10
DENOMINATOR = 2 * CM_PER_METRE


def credit(length, tail, rate):
    """Count half-price centimetres once, full-price ones twice."""
    units = 2 * length - min(length, tail)
    return (units * rate + DENOMINATOR // 2) // DENOMINATOR


def solve(value):
    """Split the running credit between pieces in counter order."""
    sold = value["sold"]
    rate = value["rate"]
    tail = sold % CM_PER_METRE
    returned, eligible = value.get("previous", [0, 0])
    paid = credit(eligible, tail, rate)
    amounts = []
    for index, (length, left, right) in enumerate(value["pieces"], 1):
        good = length - left - right
        if good < 0:
            return {"piece": index, "error": "trim"}
        returned += length
        if returned > sold:
            return {"piece": index, "error": "length"}

        eligible += good // CUT * CUT
        total = credit(eligible, tail, rate)
        amounts.append(total - paid)
        paid = total
    return amounts
