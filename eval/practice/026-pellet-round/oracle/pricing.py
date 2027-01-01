"""Prices in whole cents for weights in whole kilograms."""

KG_PER_TONNE = 1000


def rate_for(rates, total):
    """Return the cents per tonne that a round of this total weight pays."""
    return max((start, cents) for start, cents in rates if start <= total)[1]


def price(kg, rate):
    """Round to the nearest cent, half a cent up."""
    return (kg * rate + KG_PER_TONNE // 2) // KG_PER_TONNE


def shares(amount, count):
    """Split an amount so that the first shares take the odd cents."""
    each, odd = divmod(amount, count)
    return [each + (n < odd) for n in range(count)]
