"""Proof both faces and reconcile the foil spent on every impression."""

from dataclasses import dataclass


@dataclass
class Impression:
    colour: str
    spent: int = 0


class Press:
    def __init__(self, sheet):
        self.sheet = sheet
        self.impressions = {}
        self.marks = []

    def register(self, name, side, position):
        """Multiple registration marks may share a point."""
        if name in self.marks:
            return "duplicate"
        face = self.sheet.exposed(side, position)
        if face is None:
            return "outside"
        face.marks.append(name)
        self.marks.append(name)
        return None

    def stamp(self, number, colour, side, positions):
        """Spend foil even where the die misses the paper."""
        ink = Impression(colour)
        self.impressions[number] = ink
        for position in positions:
            ink.spent += 1
            face = self.sheet.exposed(side, position)
            if face is not None:
                face.stamp = number

    def proof(self):
        """Read both faces without changing the state of the press."""
        proof = Proof(self)
        return proof.render()


class Proof:
    def __init__(self, press):
        self.press = press
        self.sheet = press.sheet
        self.visible = {}
        self.counts = dict.fromkeys(press.impressions, 0)

    def pixel(self, side, x, y):
        face = self.sheet.exposed(side, (x, y))
        if face is None:
            return "-"
        if face.stamp is not None:
            self.counts[face.stamp] += 1
            return self.press.impressions[face.stamp].colour
        for name in face.marks:
            self.visible[name] = [name, side, x, y]
        return "."

    def image(self, side):
        rows = []
        for y in range(self.sheet.height):
            pixels = [
                self.pixel(side, x, y)
                for x in range(self.sheet.width)
            ]
            rows.append("".join(pixels))
        return rows

    def thickness(self):
        """Maximum stack depth, and the number of grid positions at that depth."""
        depths = [len(stack) for stack in self.sheet.stacks.values()]
        maximum = max(depths, default=0)
        return [maximum, depths.count(maximum)]

    def losses(self):
        """Count hidden and discarded foil with the original pass number."""
        return [
            [number, ink.spent - self.counts[number]]
            for number, ink in self.press.impressions.items()
        ]

    def register(self):
        return [
            self.visible[name]
            for name in self.press.marks
            if name in self.visible
        ]

    def render(self):
        top = self.image("T")
        bottom = self.image("B")
        return {
            "top": top,
            "bottom": bottom,
            "marks": self.register(),
            "waste": self.losses(),
            "thickest": self.thickness(),
        }
