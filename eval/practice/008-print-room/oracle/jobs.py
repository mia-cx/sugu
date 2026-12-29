"""Jobs, and the waiting ones in an order that makes the next one quick to find."""

from collections import Counter, defaultdict
from heapq import heappop, heappush


class Job:
    __slots__ = ("place", "submitted", "person", "pages", "kind", "urgent", "state", "printer", "start", "end", "tries", "in_oldest", "in_fairest")

    def __init__(self, place, submitted, person, pages, kind):
        self.place = place  # its number in the order of submission
        self.submitted = submitted
        self.person, self.pages, self.kind = person, pages, kind
        self.urgent = False
        self.state = "waiting"
        self.printer = self.start = self.end = None
        self.tries = 0
        self.in_oldest = False  # whether it has an entry there, see Waiting
        self.in_fairest = None  # its latest entry there


class Waiting:
    """Waiting jobs, kept in one line for each person, kind of paper and urgency.

    Only the first job of a line can be next. For each kind, `oldest` ranks those by submission,
    and `fairest` by urgency, pages and submission. An entry in there is only a hint: it is
    dropped when it turns out that the line, the pages or the person's printing have changed. So
    every such change adds new entries.
    """

    def __init__(self, at_once, patience):
        self.at_once, self.patience = at_once, patience
        self.lines = defaultdict(dict)  # by person, then by (kind, urgent)
        self.oldest, self.fairest = defaultdict(list), defaultdict(list)
        self.count = Counter()  # waiting jobs by person
        self.total = 0
        self.printing = Counter()  # printing jobs by person
        self.pages = Counter()

    # Changes

    def add(self, job):
        self.count[job.person] += 1
        self.total += 1
        self.line_up(job)

    def line_up(self, job):
        line = self.lines[job.person].setdefault((job.kind, job.urgent), [])
        heappush(line, (job.place, job))
        self.rank(job.person, job.kind, job.urgent)

    def withdrawn(self, job):
        self.count[job.person] -= 1
        self.total -= 1
        self.rank(job.person, job.kind, job.urgent)

    def started(self, job):
        self.count[job.person] -= 1
        self.total -= 1
        self.pages[job.person] += job.pages
        self.printing[job.person] += 1
        self.rank_all(job.person)

    def stopped(self, job, keeps_pages):
        self.printing[job.person] -= 1
        if not keeps_pages:
            self.pages[job.person] -= job.pages
        self.rank_all(job.person)

    # Ranking

    def first(self, person, kind, urgent):
        line = self.lines[person].get((kind, urgent))
        while line:
            job = line[0][1]
            if job.state == "waiting" and job.urgent == urgent:
                return job
            heappop(line)
        return None

    def rank(self, person, kind, urgent):
        if self.printing[person] >= self.at_once:
            return
        job = self.first(person, kind, urgent)
        if job:
            if not job.in_oldest:
                job.in_oldest = True
                heappush(self.oldest[kind], (job.place, job))
            entry = (not urgent, self.pages[person], job.place, job)
            if job.in_fairest != entry:
                job.in_fairest = entry
                heappush(self.fairest[kind], entry)

    def rank_all(self, person):
        if self.printing[person] < self.at_once:
            for kind, urgent in self.lines[person]:
                self.rank(person, kind, urgent)

    def is_first(self, job):
        return (
            job.state == "waiting"
            and self.printing[job.person] < self.at_once
            and self.first(job.person, job.kind, job.urgent) is job
        )

    def next(self, kinds, now):
        """The job that a printer with these kinds of paper takes now."""
        best = None
        for kind in kinds:
            ranked = self.oldest[kind]
            while ranked and not self.is_first(ranked[0][1]):
                heappop(ranked)[1].in_oldest = False
            if ranked and (best is None or ranked[0] < best):
                best = ranked[0]
        if best and best[-1].submitted + self.patience <= now:
            return best[-1]

        best = None
        for kind in kinds:
            ranked = self.fairest[kind]
            while ranked and not self.is_current(ranked[0]):
                entry = heappop(ranked)
                if entry[-1].in_fairest is entry:
                    entry[-1].in_fairest = None
            if ranked and (best is None or ranked[0] < best):
                best = ranked[0]
        return best and best[-1]

    def is_current(self, entry):
        ordinary, pages, _, job = entry
        return ordinary != job.urgent and pages == self.pages[job.person] and self.is_first(job)
