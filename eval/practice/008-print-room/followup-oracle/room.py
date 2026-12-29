"""The print room: what each event does, second by second."""

from heapq import heappop, heappush

from jobs import Job, Waiting


class Printer:
    def __init__(self, place, about):
        self.place = place
        self.name, self.kinds, self.pace = about["name"], about["kinds"], about["pace"]
        self.job = None
        self.ready_at = None
        self.jammed = False
        self.jobs = self.pages = self.busy = 0
        self.paper = about.get("paper")  # None never runs out
        self.still = False
        self.stood_still = 0

    def enough_for(self, job):
        return self.paper is None or job.pages <= self.paper


class Room:
    def __init__(self, day):
        self.printers = {about["name"]: Printer(i, about) for i, about in enumerate(day["printers"])}
        self.idle = {printer.place: printer for printer in self.printers.values()}
        self.finishing = []  # (time, two places to break ties, printer, job), also of stopped jobs
        self.kinds = {kind for printer in self.printers.values() for kind in printer.kinds}
        self.most_pages, self.most_waiting = day["most_pages"], day["most_waiting"]
        self.waiting = Waiting(day["at_once"], day["patience"])
        self.jobs = {}
        self.longest_queue = 0

    def run(self, events):
        at = 0
        while True:
            while self.finishing and not self.is_printing(self.finishing[0]):
                heappop(self.finishing)
            if not self.finishing and at == len(events):
                return
            now = min(step[0][0] for step in (self.finishing, events[at:at + 1]) if step)
            self.finish_jobs(now)
            while at < len(events) and events[at][0] == now:
                _, action, *details = events[at]
                getattr(self, action)(now, *details)
                at += 1
            self.start_jobs(now)
            self.longest_queue = max(self.longest_queue, self.waiting.total)

    # What printers do

    def is_printing(self, entry):
        ready_at, _, _, printer, job = entry
        return printer.job is job and printer.ready_at == ready_at

    def finish_jobs(self, now):
        while self.finishing and self.finishing[0][0] == now:
            entry = heappop(self.finishing)
            if self.is_printing(entry):
                _, _, _, printer, job = entry
                printer.jobs += 1
                printer.pages += job.pages
                job.state, job.end = "done", now
                self.stop(printer, now)

    def stop(self, printer, now, keeps_pages=True):
        job, printer.job = printer.job, None
        self.idle[printer.place] = printer
        printer.busy += now - job.start
        if printer.paper is not None:
            printer.paper -= -(-(now - job.start) // printer.pace)  # every page that was begun
        self.waiting.stopped(job, keeps_pages)

    def start_jobs(self, now):
        for _, printer in sorted(self.idle.items()):
            if printer.jammed or printer.still:
                continue
            job = self.waiting.next(printer.kinds, now)
            if job and printer.enough_for(job):
                self.start(printer, job, now)
            elif job:
                printer.still = True
                printer.stood_still += 1

    def start(self, printer, job, now):
        job.state, job.printer, job.start = "printing", printer, now
        job.tries += 1
        printer.job = job
        printer.ready_at = now + job.pages * printer.pace
        del self.idle[printer.place]
        heappush(self.finishing, (printer.ready_at, printer.place, job.place, printer, job))
        self.waiting.remove(job)
        self.waiting.started(job)

    # Events

    def submit(self, now, number, person, pages, kind):
        job = self.jobs[number] = Job(len(self.jobs), now, person, pages, kind)
        full = self.waiting.count[person] >= self.most_waiting
        if pages > self.most_pages or kind not in self.kinds or full:
            job.state, job.end = "refused", now
        else:
            self.waiting.add(job)

    def rush(self, _now, number):
        job = self.jobs.get(number)
        if not job or job.urgent:
            return
        job.urgent = True
        if job.state == "waiting":
            self.waiting.rank(job.person, job.kind, False)
            self.waiting.line_up(job)

    def cancel(self, now, number):
        job = self.jobs.get(number)
        if not job or job.state not in ("waiting", "printing"):
            return
        was_waiting = job.state == "waiting"
        job.state, job.end = "cancelled", now
        if was_waiting:
            self.waiting.remove(job)
        else:
            self.stop(job.printer, now)

    def jam(self, now, name):
        printer = self.printers[name]
        printer.jammed = True
        job = printer.job
        if job:
            self.stop(printer, now, keeps_pages=False)
            job.state, job.printer, job.start = "waiting", None, None
            self.waiting.add(job)

    def paper(self, _now, name, sheets):
        printer = self.printers[name]
        printer.paper += sheets
        printer.still = False

    def clear(self, _now, name):
        self.printers[name].jammed = False
