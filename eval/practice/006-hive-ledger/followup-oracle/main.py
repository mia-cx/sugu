"""Answer a list of commands to the hive ledger."""

from ledger import Ledger, Problem

COMMANDS = ("add", "move", "melt", "open", "close", "abandon", "undo", "redo", "show", "mark", "back")


def answer(ledger, command):
    name, *details = command
    assert name in COMMANDS
    try:
        result = getattr(ledger, name)(*details)
    except Problem as problem:
        return {"problem": str(problem)}
    return "ok" if result is None else result


def solve(request):
    ledger = Ledger(request["hives"], request["room"])
    return [answer(ledger, command) for command in request["commands"]]
