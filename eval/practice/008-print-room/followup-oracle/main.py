"""Replay a day in the print room and report on it."""

from room import Room


def about_job(job):
    return {
        "state": job.state,
        "printer": job.printer and job.printer.name,
        "start": job.start,
        "end": job.end,
        "tries": job.tries,
    }


def about_printer(printer):
    report = {"name": printer.name, "jobs": printer.jobs, "pages": printer.pages, "busy": printer.busy}
    if printer.paper is not None:
        report |= {"paper": printer.paper, "stood_still": printer.stood_still}
    return report


def solve(day):
    room = Room(day)
    room.run(day["events"])
    return {
        "jobs": [about_job(room.jobs[number]) for number in day["ask"]],
        "printers": [about_printer(printer) for printer in room.printers.values()],
        "longest_queue": room.longest_queue,
    }
