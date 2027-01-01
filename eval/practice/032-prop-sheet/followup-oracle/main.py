"""Answer questions about a prop sheet and change it."""

from sheet import field, read, write


class Sheet:
    def __init__(self, text):
        self.entries = read(text)

    def locate(self, prop, name):
        """Return the position of a field, or None."""
        for position, entry in enumerate(self.entries):
            if entry.prop == prop and entry.name == name:
                return position
        return None

    def show(self, prop, name):
        position = self.locate(prop, name)
        return [] if position is None else self.entries[position].parts

    def find(self, text):
        """Return the props with this exact part, in the order of the sheet."""
        found = [entry.prop for entry in self.entries if entry.name is not None and text in entry.parts]
        return list(dict.fromkeys(found))

    def set(self, prop, name, parts):
        known = [position for position, entry in enumerate(self.entries) if entry.prop == prop]
        if not known:
            return "no prop"
        position = self.locate(prop, name)
        new = [field(prop, name, parts)] if parts else []
        if position is None:
            self.entries[known[-1] + 1:known[-1] + 1] = new
        else:
            self.entries[position:position + 1] = new
        return "ok"

    def add(self, prop, name, part):
        return self.set(prop, name, [*self.show(prop, name), part])


def solve(value):
    """Return the answer to every command and the sheet at the end."""
    sheet = Sheet(value["file"])
    actions = {"show": sheet.show, "find": sheet.find, "set": sheet.set, "add": sheet.add}
    answers = [actions[action](*details) for action, *details in value["commands"]]
    return {"answers": answers, "file": write(sheet.entries)}
