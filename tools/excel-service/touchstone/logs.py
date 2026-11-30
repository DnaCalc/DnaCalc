"""Compact logs for the broker: one gzip record per batch, the environment list, the waits log, stats."""
from collections import deque
from datetime import datetime, timezone, timedelta
import gzip
import hashlib
import json
import os
from pathlib import Path
import statistics
import sys
import threading
import time


def utc():
    return datetime.now(timezone.utc)


def compact(obj):
    return json.dumps(obj, ensure_ascii=True, separators=(",", ":"), allow_nan=False)


REPLACE_RETRY_SECONDS = 1.0


def replace_retrying(source, target, seconds=None):
    """os.replace that waits briefly for a reader to let go (Windows refuses a rename onto a file that is open)."""
    limit = time.monotonic() + (REPLACE_RETRY_SECONDS if seconds is None else seconds)
    delay = 0.01
    while True:
        try:
            os.replace(source, target)
            return
        except PermissionError:
            if time.monotonic() >= limit:
                raise
            time.sleep(delay)
            delay = min(delay * 2, 0.1)


def write_atomic(path, text, durable=False):
    tmp = path.with_name(path.name + ".tmp")
    with tmp.open("w", encoding="ascii") as stream:
        stream.write(text)
        if durable:
            stream.flush()
            os.fsync(stream.fileno())
    replace_retrying(tmp, path)


class BackgroundWriter:
    """One daemon thread that does the disk I/O of diagnostics, so the event loop never waits on a disk (dc-lbq7e).

    `post(name, job)` keeps only the newest job per name; a job that raises is the job's own business (the
    StorageHealth wrappers inside it record failures)."""

    def __init__(self):
        self.lock = threading.Lock()
        self.jobs = {}
        self.order = deque()
        self.wake = threading.Event()
        self.idle = threading.Event()
        self.idle.set()
        self.thread = threading.Thread(target=self._run, daemon=True, name="diagnostics-writer")
        self.thread.start()

    def post(self, name, job):
        with self.lock:
            if name not in self.jobs:
                self.order.append(name)
            self.jobs[name] = job
            self.idle.clear()
        self.wake.set()

    def _run(self):
        while True:
            self.wake.wait()
            while True:
                with self.lock:
                    if not self.order:
                        self.wake.clear()
                        self.idle.set()
                        break
                    name = self.order.popleft()
                    job = self.jobs.pop(name)
                try:
                    job()
                except Exception:
                    pass

    def drain(self, timeout=5.0):
        """Wait until every posted job has run (stop and tests)."""
        return self.idle.wait(timeout)


class StorageHealth:
    """Keep diagnostics I/O failures out of the serving path and report each transition."""

    def __init__(self):
        self.errors = {}
        self.lock = threading.Lock()

    def attempt(self, name, write, *args):
        try:
            write(*args)
        except OSError as error:
            with self.lock:
                if name not in self.errors:
                    try:
                        print(f"DEGRADED Touchstone cannot write {name}: {error}", file=sys.stderr, flush=True)
                    except OSError:
                        pass
                self.errors[name] = str(error)
            return False
        with self.lock:
            self.errors.pop(name, None)
        return True

    def summary(self):
        with self.lock:
            return ", ".join(sorted(self.errors))


def append(path, data, durable):
    """Roll back a partial append so the next successful write can still be read."""
    with path.open("ab", buffering=0) as stream:
        end = stream.seek(0, os.SEEK_END)
        try:
            if stream.write(data) != len(data):
                raise OSError("short diagnostic write")
            if durable:
                os.fsync(stream.fileno())
        except OSError:
            stream.truncate(end)
            raise


class BatchLog:
    """log/YYYY-MM-DD.jsonl.gz: gzip members of up to 64 records, each flushed and fsynced.

    A batch of 100 calls or more is written at once (fsync per batch); small batches wait for the next flush
    (at most one second, or 64 records) so that a stream of one-call questions does not cost a gzip header per
    call.  A record is therefore at most one second from disk after a crash, and never a small one before a big one."""

    def __init__(self, directory, storage=None, background=False):
        self.storage = storage if storage is not None else StorageHealth()
        self.directory = Path(directory)
        self.directory.mkdir(parents=True, exist_ok=True)
        self.background = background             # write() never touches the disk: the timer thread does (dc-lbq7e)
        self.lock = threading.Lock()             # guards `pending` only, never held across disk I/O
        self.io_lock = threading.Lock()          # one flush at a time
        self.pending = []
        self.stopped = threading.Event()
        self.wake = threading.Event()
        self.thread = threading.Thread(target=self._timer, daemon=True)
        self.thread.start()

    def _timer(self):
        while not self.stopped.is_set():
            self.wake.wait(1.0)
            self.wake.clear()
            if self.stopped.is_set():
                return
            self.flush()

    def write(self, record):
        now = utc()
        record = {"utc": now.isoformat(timespec="milliseconds"), **record}
        line = compact(record) + chr(10)
        with self.lock:
            # Retain one bounded batch of records during an outage.
            if len(self.pending) < 64:
                self.pending.append((now, line))
            big = record.get("calls", 0) >= 100 or record.get("kind") != "batch" or len(self.pending) >= 64
        if big:
            if self.background:
                self.wake.set()
            else:
                self.flush()

    def flush(self):
        with self.io_lock:
            while True:
                with self.lock:
                    if not self.pending:
                        return
                    snapshot = list(self.pending)
                day = snapshot[0][0].strftime("%Y-%m-%d")
                taken = [item for item in snapshot if item[0].strftime("%Y-%m-%d") == day]
                data = gzip.compress("".join(line for _, line in taken).encode("ascii"), compresslevel=6)
                if not self.storage.attempt("batch log", append, self.directory / (day + ".jsonl.gz"), data, True):
                    return
                with self.lock:
                    written = set(id(item) for item in taken)
                    self.pending = [item for item in self.pending if id(item) not in written]

    def close(self):
        self.stopped.set()
        self.wake.set()
        self.flush()

    @staticmethod
    def read(directory, since=None):
        for path in sorted(Path(directory).glob("*.jsonl.gz")):
            if since and path.stem.split(".")[0] < since.strftime("%Y-%m-%d"):
                continue
            with gzip.open(path, "rt", encoding="ascii") as stream:
                for line in stream:
                    record = json.loads(line)
                    if since and record["utc"] < since.isoformat():
                        continue
                    yield record


class EnvLog:
    """envs.jsonl: one entry per distinct environment; env_id is the hash of the entry."""

    def __init__(self, path, storage=None, writer=None):
        self.path = Path(path)
        self.storage = storage if storage is not None else StorageHealth()
        self.writer = writer
        self.known = {}
        self.dirty = False
        if self.path.exists():
            for line in self.path.read_text(encoding="ascii").splitlines():
                entry = json.loads(line)
                self.known[entry["env_id"]] = entry

    def add(self, env_id, env, extra=None):
        if env_id in self.known:
            return False
        entry = {"env_id": env_id, "first_seen_utc": utc().isoformat(timespec="seconds"), "env": env, **(extra or {})}
        self.known[env_id] = entry
        self.dirty = True
        self.flush()
        return True

    def flush(self):
        if self.writer is not None:
            if self.dirty:
                self.writer.post(self.path.name, self.write_now)
            return
        self.write_now()

    def write_now(self):
        if self.dirty:
            text = "".join(compact(entry) + "\n" for entry in list(self.known.values()))
            self.dirty = not self.storage.attempt(self.path.name, write_atomic, self.path, text, True)


WAIT_KINDS = ("transport", "queue", "excel-calc", "excel-start", "refused-kind", "job-route", "client-timeout",
              "worker-down")


class LineLog:
    """A JSONL diagnostic with a bounded buffer when storage is unavailable."""

    def __init__(self, path, storage=None, writer=None):
        self.path = Path(path)
        self.storage = storage if storage is not None else StorageHealth()
        self.writer = writer                     # with a writer, write() only queues; the writer thread appends
        self.lock = threading.Lock()             # guards `pending` only
        self.io_lock = threading.Lock()
        self.pending = deque(maxlen=64)

    def write(self, record):
        line = compact({"utc": utc().isoformat(timespec="milliseconds"), **record})
        with self.lock:
            self.pending.append(line + "\n")
        if self.writer is not None:
            self.writer.post(self.path.name, self.flush)
        else:
            self.flush()

    def flush(self):
        with self.io_lock:
            with self.lock:
                lines = list(self.pending)
            if lines and self.storage.attempt(self.path.name, append, self.path, "".join(lines).encode("ascii"), False):
                with self.lock:
                    for _ in range(min(len(lines), len(self.pending))):
                        self.pending.popleft()


class WaitsLog(LineLog):
    """log/waits.jsonl: every request over its budget (1 s + 10 us per call), queueing over 250 ms, refusals
    of unsupported kinds, job-route use, workers down, and waits the lanes report."""

    def add(self, kind, **data):
        if kind not in WAIT_KINDS:
            raise ValueError(kind)
        self.write({"kind": kind, **data})

    @staticmethod
    def summary(path, since=None):
        counts, seconds = {}, {}
        path = Path(path)
        if not path.exists():
            return {}
        for line in path.read_text(encoding="ascii").splitlines():
            record = json.loads(line)
            if since and record["utc"] < since.isoformat():
                continue
            kind = record["kind"]
            counts[kind] = counts.get(kind, 0) + 1
            seconds[kind] = seconds.get(kind, 0.0) + record.get("seconds", 0.0)
        return {k: {"count": counts[k], "seconds": round(seconds[k], 3)} for k in sorted(counts)}


def percentile(values, fraction):
    if not values:
        return None
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * fraction))]


def stats(directory, since=None):
    batches = 0
    calls = 0
    cells = 0
    by_worker = {}
    ms = []
    waits = []
    seconds_busy = {}
    functions = {}
    first = last = None
    for record in BatchLog.read(directory, since):
        if record.get("kind") != "batch":
            continue
        batches += 1
        calls += record["calls"]
        cells += record.get("cells", 0)
        worker = record["worker"]
        entry = by_worker.setdefault(worker, {"batches": 0, "calls": 0, "busy_ms": 0.0})
        entry["batches"] += 1
        entry["calls"] += record["calls"]
        entry["busy_ms"] += record["ms"]["total"]
        ms.append(record["ms"]["total"])
        waits.append(record["ms"]["queued"])
        for f, n in record["fns"].items():
            functions[f] = functions.get(f, 0) + n
        first = first or record["utc"]
        last = record["utc"]
    for entry in by_worker.values():
        entry["calls_per_busy_second"] = round(entry["calls"] / (entry["busy_ms"] / 1000), 1) if entry["busy_ms"] else None
        entry["busy_ms"] = round(entry["busy_ms"], 1)
    return {"batches": batches, "calls": calls, "cells": cells, "first_utc": first, "last_utc": last,
            "batch_ms_p50": percentile(ms, .5), "batch_ms_p99": percentile(ms, .99),
            "queue_ms_p50": percentile(waits, .5), "queue_ms_p99": percentile(waits, .99),
            "workers": by_worker, "top_functions": dict(sorted(functions.items(), key=lambda kv: -kv[1])[:10])}


def env_hash(env):
    return hashlib.sha256(compact(env).encode("ascii")).hexdigest()[:12]
