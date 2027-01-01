"""Score a recorded race, including trial rounds that never took place."""

from dataclasses import dataclass, field

from course import Course


STROKES = (1, 2, 3, 4)
REST = 0


@dataclass
class Crew:
    position: int = 0
    coins: int = 0
    spent: set = field(default_factory=set)

    def accepts(self, stroke):
        return stroke not in self.spent

    def play(self, stroke, landing):
        self.position = landing
        if stroke == REST:
            self.spent.clear()
        else:
            self.spent.add(stroke)

    def hand(self):
        return [stroke for stroke in STROKES if self.accepts(stroke)]

    def standing(self):
        return self.coins, self.position

    def report(self):
        return [self.position, self.coins, self.hand()]


@dataclass
class Round:
    strokes: list
    landings: list
    awards: list

    def report(self):
        return {
            "land": self.landings,
            "bells": self.awards,
        }

    def apply(self, crews):
        for crew, stroke, landing in zip(crews, self.strokes, self.landings):
            crew.play(stroke, landing)
        for _, shares in self.awards:
            for crew, share in zip(crews, shares):
                crew.coins += share


class Race:
    def __init__(self, value):
        self.crews = [Crew() for _ in range(value["crews"])]
        self.course = Course(dict(value["currents"]), value["bells"], value.get("chain", False))
        self.finish = self.course.bells[-1][0]
        self.marker = 0
        self.over = False

    def problem(self, strokes):
        """Check the entire play before any crew spends a card."""
        if self.over:
            return "over"
        if len(strokes) != len(self.crews):
            return "crew"
        if any(stroke != REST and stroke not in STROKES for stroke in strokes):
            return "card"
        for crew, stroke in zip(self.crews, strokes):
            if not crew.accepts(stroke):
                return "spent"
        return None

    def plan(self, strokes):
        """Trials and scored rounds get exactly the same calculation."""
        starts = [crew.position for crew in self.crews]
        landings = self.course.advance(starts, strokes)
        awards = self.course.awards(landings, self.marker)
        return Round(strokes, landings, awards)

    def commit(self, turn):
        """Only a successful row changes the table."""
        turn.apply(self.crews)
        self.course.remove(turn.awards)
        self.marker = (self.marker + 1) % len(self.crews)
        if max(turn.landings) >= self.finish:
            self.over = True

    def event(self, event):
        action, strokes = event
        error = self.problem(strokes)
        if error:
            return error
        turn = self.plan(strokes)
        if action == "row":
            self.commit(turn)
        return turn.report()

    def winners(self):
        """Award joint wins when both coins and final position agree."""
        if not self.over:
            return []
        best = max(crew.standing() for crew in self.crews)
        return [
            seat
            for seat, crew in enumerate(self.crews, 1)
            if crew.standing() == best
        ]

    def report(self, results):
        return {
            "results": results,
            "crews": [crew.report() for crew in self.crews],
            "marker": self.marker + 1,
            "winners": self.winners(),
        }


def solve(value):
    """Replay the event sheet and return the final state of the race."""
    race = Race(value)
    results = [race.event(event) for event in value["events"]]
    return race.report(results)
