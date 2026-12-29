"""Referee for the card game Night Market."""

OWNER_SHARE = 5
FINISH_BONUS = 10


class Foul(Exception):
    """The name of the broken rule."""


def number(card):
    return int(card[1])


def color(card):
    return card[0]


def family(cards):
    return len({number(card) for card in cards}) == 1


def proper_stall(cards):
    if len(cards) < 3:
        return False
    if family(cards):
        return True
    numbers = sorted(number(card) for card in cards)
    return len({color(card) for card in cards}) == 1 and numbers[-1] - numbers[0] == len(cards) - 1


def right_payment(card, paid):
    total = sum(map(number, paid))
    return (
        len({color(p) for p in paid}) == 1
        and color(paid[0]) != color(card)
        and total >= number(card)
        and total - min(map(number, paid)) < number(card)
    )


class Game:
    def __init__(self, start):
        self.players = start["players"]
        self.hands = {name: set(start["hands"][name]) for name in self.players}
        self.points = dict.fromkeys(self.players, 0)
        self.market, self.deck = set(start["market"]), list(reversed(start["deck"]))
        self.stalls = []  # (owner, cards)
        self.passes = 0
        self.finished = False

    def play(self, player, move):
        if self.finished:
            raise Foul("game over")
        kind, *details = move
        self.passes = self.passes + 1 if kind == "pass" else 0
        actions = {"buy": self.buy, "lay": self.lay, "add": self.add, "draw": self.draw, "pass": self.stand_by}
        actions[kind](player, *details)
        if not self.hands[player]:
            self.points[player] += FINISH_BONUS
            self.finished = True
        if self.passes == len(self.players):
            self.finished = True
        if self.finished:
            for name, hand in self.hands.items():
                self.points[name] -= sum(map(number, hand))

    def require(self, player, cards):
        if len(set(cards)) < len(cards) or not self.hands[player].issuperset(cards):
            raise Foul("not in hand")

    def buy(self, player, card, paid):
        if card not in self.market:
            raise Foul("not in the market")
        self.require(player, paid)
        if not right_payment(card, paid):
            raise Foul("wrong payment")
        self.hands[player] -= set(paid)
        self.hands[player].add(card)
        self.market.remove(card)
        if self.deck:
            self.market.add(self.deck.pop())

    def lay(self, player, cards):
        self.require(player, cards)
        self.stalls.append((player, []))
        self.put_down(player, len(self.stalls), cards)

    def add(self, player, stall, cards):
        if not 1 <= stall <= len(self.stalls):
            raise Foul("no such stall")
        self.require(player, cards)
        self.put_down(player, stall, cards)
        owner = self.stalls[stall - 1][0]
        if owner != player:
            self.points[owner] += OWNER_SHARE

    def put_down(self, player, stall, cards):
        table = self.stalls[stall - 1][1]
        table += cards
        if not proper_stall(table):
            raise Foul("not a stall")
        self.hands[player] -= set(cards)
        self.points[player] += sum(map(number, cards)) * (2 if family(table) else 1)

    def draw(self, player):
        if not self.deck:
            raise Foul("deck is empty")
        self.hands[player].add(self.deck.pop())

    def stand_by(self, _player):
        if self.deck:
            raise Foul("must draw")

    def scores(self):
        def rank(name):
            return -self.points[name], len(self.hands[name])

        ranks = sorted(map(rank, self.players))
        return [
            {"player": name, "points": self.points[name], "left": len(self.hands[name]), "place": ranks.index(rank(name)) + 1}
            for name in sorted(self.players, key=rank)
        ]


def solve(start):
    game = Game(start)
    for turn, move in enumerate(start["moves"]):
        player = game.players[turn % len(game.players)]
        try:
            game.play(player, move)
        except Foul as foul:
            return {"foul": {"move": turn + 1, "player": player, "rule": str(foul)}}
    return {"finished": game.finished, "scores": game.scores()}
