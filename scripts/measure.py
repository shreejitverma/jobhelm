#!/usr/bin/env python3
"""Measures JobHelm against section 5 of docs/QUALITY.md.

Starts the release build with 10,000 jobs and 500 applications in a temporary
folder, asks for everything a page asks for, and prints how long it took. It
changes nothing outside that folder, and reaches no other computer.

    cargo build --release -p jobhelm-core --example seed && cargo build --release
    scripts/measure.py
"""

import http.client
import json
import os
import pathlib
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
RELEASE = ROOT / "target" / "release"
PORT = 47655
ROUNDS = 20
START_SECONDS = 1.0
ANSWER_MS = 200
MEMORY_MB = 150
FILE_MB = 30
SENTENCES = "Led a team of 6 nurses and planned the shifts of a busy ward.\n" * 60


class Server:
    def __init__(self, folder):
        began = time.perf_counter()
        command = [RELEASE / "jobhelm", "--data-dir", folder, "--port", str(PORT), "--no-open"]
        self.process = subprocess.Popen(command, stdout=subprocess.DEVNULL)
        while True:
            try:
                self.ask("GET", "/")
                break
            except OSError:
                if self.process.poll() is not None or time.perf_counter() - began > 20:
                    sys.exit("JobHelm did not start.")
                time.sleep(0.005)
        self.started = time.perf_counter() - began

    def ask(self, method, path, body=None):
        connection = http.client.HTTPConnection("127.0.0.1", PORT, timeout=30)
        headers = {"X-JobHelm": "1", "Content-Type": "application/json"}
        data = None if body is None else json.dumps(body)
        try:
            connection.request(method, path, data, headers)
            answer = connection.getresponse()
            content = answer.read()
        finally:
            connection.close()
        if answer.status >= 400:
            sys.exit(f"{method} {path}: {answer.status} {content[:200]!r}")
        return content

    def json(self, method, path, body=None):
        return json.loads(self.ask(method, path, body))

    def memory(self):
        shown = subprocess.run(
            ["ps", "-o", "rss=", "-p", str(self.process.pid)], check=True, capture_output=True, text=True
        )
        return int(shown.stdout) / 1024

    def stop(self):
        self.process.terminate()
        self.process.wait()


def requests(server):
    """Every request a page makes, by what the user would call it."""
    job = server.json("GET", "/api/jobs?limit=1")["items"][0]["id"]
    applications = server.json("GET", "/api/applications")
    application = applications[0]
    person = server.json("GET", "/api/people")[0]
    cv = server.json("POST", "/api/cvs", {"text": "Robin Example\nrobin@example.com\n" + SENTENCES})
    draft = {k: v for k, v in application.items() if k not in ("id", "created_at", "cv_name")}
    rows = "Company,Role,Status,Date\n" + "".join(
        f"Harbour {n},Cook {n},Applied,2026-0{n % 9 + 1}-1{n % 9}\n" for n in range(500)
    )
    turn = {"count": 0}

    def edit():
        turn["count"] += 1
        draft["notes"] = f"Note {turn['count']}"
        path = f"/api/applications/{application['id']}"
        draft["updated_at"] = server.json("PUT", path, draft)["updated_at"]

    def add_and_remove_job():
        new = {"title": "Cook", "company": "Cafe", "location": "", "url": "", "text": SENTENCES}
        added = server.json("POST", "/api/jobs", new)["job"]
        server.ask("DELETE", f"/api/jobs/{added['id']}?based_on={added['described_at']}")

    def get(path):
        return lambda: server.ask("GET", path)

    def post(path, body):
        return lambda: server.ask("POST", path, body)

    return {
        "the page itself": get("/"),
        "jobs": get("/api/jobs?limit=50"),
        "jobs, last page": get("/api/jobs?limit=50&offset=9900"),
        "jobs with a word": get("/api/jobs?limit=50&text=nurse"),
        "jobs with a word in no job": get("/api/jobs?limit=50&text=zebra"),
        "jobs with three words": get("/api/jobs?limit=50&text=remote%20python%20nurse"),
        "jobs at a level": get("/api/jobs?limit=50&levels=senior"),
        "jobs at a level or without one": get(
            "/api/jobs?limit=50&levels=entry,unstated&place=Germany&text=nurse"
        ),
        "jobs in a place": get("/api/jobs?limit=50&place=Berlin"),
        "jobs in a place, with a word": get("/api/jobs?limit=50&place=Germany&text=nurse"),
        "jobs in a place nobody knows": get("/api/jobs?limit=50&place=Qwertyville"),
        "jobs that state pay": get("/api/jobs?limit=50&states_pay=true"),
        "jobs of the last week": get("/api/jobs?limit=50&posted_within_days=7"),
        "jobs, all filters": get(
            "/api/jobs?limit=50&place=Leeds&text=nurse&states_pay=true&posted_within_days=30"
            "&levels=senior,entry&include_closed=true&include_hidden=true"
        ),
        "one job": get(f"/api/jobs/{job}"),
        "hide a job": post(f"/api/jobs/{job}/hidden", {"hidden": False}),
        "add and remove a job": add_and_remove_job,
        "boards": get("/api/boards"),
        "starter list": get("/api/catalog"),
        "employer search, one letter": get("/api/employers?query=a"),
        "employer search": get("/api/employers?query=hospital"),
        "applications": get("/api/applications"),
        "save an application": edit,
        "history": get(f"/api/applications/{application['id']}/history"),
        "overview": get("/api/overview"),
        "people": get("/api/people"),
        "people at a company": get(f"/api/people?company={person['company'].replace(' ', '%20')}"),
        "suggestions": get("/api/suggestions"),
        "mail": get("/api/mail"),
        "CVs": get("/api/cvs"),
        "one CV": get(f"/api/cvs/{cv['id']}"),
        "CV questions": get("/api/cv/questions"),
        "CV words": get("/api/cv/words"),
        "check a CV": post("/api/cv/review", {}),
        "check a CV for a job": post("/api/cv/review", {"job_id": job}),
        "AI settings": get("/api/ai"),
        "import preview, 500 rows": post(
            "/api/import/preview", {"file_name": "jobs.csv", "text": rows}
        ),
        "export": get("/api/export"),
        "licenses": get("/api/licenses"),
        "backup": get("/api/backup"),
    }


def main():
    failures = []

    def check(name, value, limit, unit):
        if value > limit:
            failures.append(name)
        print(f"{name}: {value:.1f} {unit} (limit {limit:g})")

    with tempfile.TemporaryDirectory() as folder:
        subprocess.run([RELEASE / "examples" / "seed", folder], check=True)
        size = os.path.getsize(os.path.join(folder, "jobhelm.db")) / 1e6
        print(f"data: {size:.0f} MB")
        starts = []
        for _ in range(5):
            server = Server(folder)
            starts.append(server.started)
            server.stop()
        check("start, slowest of 5", max(starts), START_SECONDS, "s")
        server = Server(folder)
        try:
            time.sleep(3)
            check("memory after starting", server.memory(), MEMORY_MB, "MB")
            print(f"\n{'request':34}{'first':>8}{'median':>8}{'slowest':>9}  ms")
            for name, ask in requests(server).items():
                times = []
                for _ in range(ROUNDS):
                    began = time.perf_counter()
                    ask()
                    times.append((time.perf_counter() - began) * 1000)
                slow = max(times) > ANSWER_MS
                if slow:
                    failures.append(name)
                print(
                    f"{name:34}{times[0]:8.1f}{statistics.median(times):8.1f}{max(times):9.1f}"
                    + ("  TOO SLOW" if slow else "")
                )
            print()
            time.sleep(3)
            check("memory after all of that", server.memory(), MEMORY_MB, "MB")
        finally:
            server.stop()
    check("program file", os.path.getsize(RELEASE / "jobhelm") / 1e6, FILE_MB, "MB")
    if failures:
        sys.exit("Over the limit: " + ", ".join(failures))


if __name__ == "__main__":
    main()
