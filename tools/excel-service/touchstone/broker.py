"""touchstone/1 broker: admission, batching, a pool of engine workers, streamed answers.

Runs on Windows under tools/excel-session/on-private-desktop.ps1 (it starts Excel through the C# workers):

    py -3 broker.py start|ensure|stop|run|status|stats|waits --state DIR

Use ensure for periodic launches. It starts a missing broker unless stop was requested and leaves a
running broker alone even when its health files are stale.

Engines are worker processes (engine.py).  Clients are local TCP connections (token file under the state
folder), the Linux relays' ssh streams (peers.py) and the v1 file queue (v1 clients keep working).
No DnaCalc imports: admission is a plug-in (--admission module:factory).
"""
import argparse
import asyncio
import collections
from contextlib import contextmanager
import errno
import hashlib
import importlib
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import threading
import time
from datetime import datetime, timezone
from concurrent.futures import ThreadPoolExecutor

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))

import batcher  # noqa: E402
import engine  # noqa: E402
import logs  # noqa: E402
import protocol  # noqa: E402
import v1  # noqa: E402

DEFAULT_STATE = Path(os.environ.get("TOUCHSTONE_DEFAULT_STATE") or r"C:\Work\DnaCalc\codex-runs\excel-service-v2")
TEST_ROOT_ENV = "TOUCHSTONE_TEST_STATE_ROOT"


class ForeignStateError(RuntimeError):
    """A test run (TOUCHSTONE_TEST_STATE_ROOT set) was about to act on a state folder that is not its own."""


def require_own_state(state):
    """Refuse to start, stop, signal or heal a broker whose state folder is outside the test root, when one is set
    (dc-wd7co: the unit tests stopped the live broker twice). Without a test root every state is the caller's own."""
    root = os.environ.get(TEST_ROOT_ENV)
    if not root:
        return
    resolved = Path(state).resolve()
    if not resolved.is_relative_to(Path(root).resolve()):
        raise ForeignStateError(f"refusing to act on broker state {resolved}: this test run owns only {root}")


def default_desktop():
    return os.environ.get("TOUCHSTONE_DESKTOP") or "DnaCalcExcelV2"
ANSWER_CACHE_SECONDS = 15 * 60
ANSWER_CACHE_BYTES = 256 * 1024 * 1024
FRAME_CALLS = 2000
BASE_DEADLINE_MS = 5000
DEADLINE_MS_PER_CALL = 0.1
# Functions whose answers depend on the call before them (measured, 2026-11-08: WEEKNUM with a return type
# outside 1, 2, 11-17, 21): they are always evaluated call by call in request order on the serial worker.
STATE_SENSITIVE = ("WEEKNUM",)
# A worker's Excel is replaced, one worker at a time, after this much work (leftovers and leaks stay bounded).
RECYCLE_CALLS = 5_000_000
RECYCLE_SECONDS = 4 * 3600
RECYCLE_BATCHES = 10_000
# Threads per worker; 0 = multithreaded calculation off. All off since 2026-12-21: with it on, one cell that
# negates the NaN ROUND(8E+307*2,-308) returns makes other cells of the same calculation come out 0 or #NUM!
# at random (=1/8, =SQRT(2), =2^-3 ...); off, 20 of 20 recalculations agree
# (codex-runs/excel-hangs/fpthreads-1221, tools/excel-session/fp-thread-job.ps1).
WORKER_MT = (0, 0, 0)
SERIAL_WORKER = 2                 # index of the worker that takes serial requests (and no isolated calls)
# Self-healing: a down worker is retried after a cool-down, at most RESTART_CAP restarts per worker per window
# (a restart is any new Excel for that worker after the first: crash, lost, timeout, failed start, heal).
HEAL_COOLDOWN = 120.0
RESTART_CAP = 3
RESTART_WINDOW = 3600.0
HEALTH_SECONDS = 30.0
SWEEP_QUEUE_SECONDS = 12
RESERVE_WORKERS = 1               # workers bulk may never fill while bulk is queued: interactive work always has one
ASYNC_FUNCTIONS = {"IMPORTCSV", "IMPORTTEXT", "IMAGE"}   # answered through an Excel async query
ASYNC_DEADLINE_MS_PER_CALL = 35000
PROBE_DEADLINE_MS = 20000        # a batch with a function never measured may be slow: wait this long before a kill
COSTS_SAVE_SECONDS = 60.0
# A call that crashed Excel when it ran alone is a recorded answer ("excel-crashed" with its arguments), never retried.
# A function with this many such calls in CRASH_WINDOW has its remaining suspect calls refused (typed, not run):
# every one would cost an Excel restart.
CRASH_BUDGET = 6
CRASH_WINDOW = 3600.0
# A call whose batch ran past its deadline (our watchdog killed Excel) is a timeout, not a crash (dc-ztvv.26.130):
# its own answer ("excel-deadline"), its own list (deadline-list.jsonl) and its own, larger budget.
# Every deadline kill costs an Excel start (and ~40 MB of diagnostic logs, dc-rgw6g): on 2026-12-03 peers resubmitted
# BETA.INV, GAMMA.DIST and MUNIT calls under fresh request ids all day (327 deadline kills, 570 worker restarts), so the
# budget per function and hour is 6, not 20; calls past it are refused typed ("excel-deadline-budget") without a start.
DEADLINE_BUDGET = 6
POISON_SECONDS = 3600.0
ISOLATION_STALL_SECONDS = 10.0
ISOLATION_TURN_SECONDS = 2.0
QUARANTINE_BATCH_CALLS = 64        # a batch at most this big that hung twice has each of its call patterns quarantined       # the isolation worker takes a waiting suspect batch at least this often
ISOLATION_FAIL_SECONDS = 300.0     # past any batch deadline: queued isolated calls fail and the worker restarts
STOP_GRACE_SECONDS = 20.0          # stop waits this long for the run process to exit before it ends the tree
STALL_NOTE_SECONDS = 1800.0
KILL_WAIT_SECONDS = 40.0           # a worker kill that takes longer is abandoned (dc-lbq7e): the slot goes down, the loop goes on
FRESH_EVERY_SECONDS = 24 * 3600.0   # the daily fresh-Excel check
FRESH_RETRY_SECONDS = 3600.0       # a check that failed is tried again no sooner than this (dc-59lfb)
FRESH_TRIES = 3                    # after this many failures in a row the check waits for the next day
RESTART_WAIT_SLACK = 30.0          # past the worker's own start/restart limit, before the broker stops waiting for it
LOOP_STALL_SECONDS = 20.0          # a main loop that has not ticked this long gets its thread stacks written to loop-stall.txt


class LoopWatchdog:
    """A thread that notices the event loop has not ticked for `limit` seconds and writes every thread's stack to
    `path`, once per stall, so the next freeze names what it waited on (dc-lbq7e). It never touches broker state."""

    def __init__(self, path, limit):
        self.path, self.limit = Path(path), limit
        self.last = time.monotonic()
        self.reported = False
        self.stopped = threading.Event()
        self.thread = threading.Thread(target=self._run, daemon=True, name="loop-watchdog")
        self.thread.start()

    def tick(self):
        self.last = time.monotonic()
        self.reported = False

    def stop(self):
        self.stopped.set()

    def _run(self):
        while not self.stopped.wait(max(0.05, min(1.0, self.limit / 4))):
            late = time.monotonic() - self.last
            if late >= self.limit and not self.reported:
                self.reported = True
                self.dump(late)

    def dump(self, late):
        import traceback
        names = {t.ident: t.name for t in threading.enumerate()}
        lines = [f"event loop silent for {late:.0f}s at {logs.utc().isoformat(timespec='seconds')}"]
        for ident, frame in sys._current_frames().items():
            lines.append(f"--- thread {names.get(ident, ident)}")
            lines.extend(traceback.format_stack(frame))
        try:
            with self.path.open("a", encoding="utf-8", errors="replace") as stream:
                stream.write("\n".join(lines) + "\n")
        except OSError:
            pass


@contextmanager
def state_lock(path):
    """Try a non-blocking state lock. Closing the file releases it on either platform."""
    with path.open("a+b") as lock:
        lock.seek(0)
        try:
            if os.name == "nt":
                import msvcrt
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as error:
            if error.errno not in (errno.EACCES, errno.EAGAIN, errno.EDEADLK):
                raise
            yield False
        else:
            yield True


class OpenAdmission:
    """Structure only: known tokens, matching value counts.  DnaCalc supplies the real policy."""

    def check(self, group):
        if protocol.is_vba_group(group):
            raise ValueError("VBA requires the authored-probe admission policy")
        protocol.group_width(group)
        if len(group["v"]) != group["n"] * protocol.group_width(group):
            raise ValueError("value count does not match the group's shape")

    def v1(self, raw, rid):
        return v1.parse_request(raw, rid)


def load_admission(spec):
    if not spec:
        return OpenAdmission()
    module, _, attr = spec.partition(":")
    mod = importlib.import_module(module)
    return getattr(mod, attr or "admission")(HERE.parents[2])


class Conn:
    """A client connection: framed reader/writer, prioritised outgoing queue."""

    def __init__(self, origin, reader, writer, compress=False):
        self.origin, self.reader, self.writer, self.compress = origin, reader, writer, compress
        self.high, self.low = asyncio.Queue(), asyncio.Queue()
        self.wake = asyncio.Event()
        self.sent_envs = set()
        self.closed = False
        self.task = None

    def send(self, kind, obj, high=False):
        if self.closed:
            return
        (self.high if high else self.low).put_nowait(protocol.pack(kind, obj, self.compress))
        self.wake.set()

    async def writer_loop(self):
        try:
            while not self.closed:
                await self.wake.wait()
                self.wake.clear()
                while not (self.high.empty() and self.low.empty()):
                    queue = self.high if not self.high.empty() else self.low
                    self.writer.write(queue.get_nowait())
                    await self.writer.drain()
        except (ConnectionError, OSError, asyncio.CancelledError):
            pass
        finally:
            self.closed = True

    def close(self):
        self.closed = True
        self.wake.set()
        try:
            self.writer.close()
        except Exception:
            pass


class V1Conn:
    """Stands in for a connection when a v1 request file is answered: collects frames into a reply."""

    def __init__(self, reply, finish):
        self.origin = "v1-local"
        self.reply, self.finish = reply, finish
        self.closed = False
        self.sent_envs = set()
        self.compress = False

    def send(self, kind, obj, high=False):
        if kind == protocol.ANSWER:
            self.reply.add(obj)
        elif kind == protocol.ERROR:
            self.reply.fail(obj.get("code", "error"), obj.get("detail"))
            self.finish()
        elif kind == protocol.DONE:
            self.finish()

    def close(self):
        self.closed = True


class Request:
    __slots__ = ("pieces", "last_seq", "priority", "echo", "serial", "t_first", "calls", "done_sent",
                 "cache_bytes", "envs", "touched", "client", "primer", "addins", "source", "excel_errors", "deadline_kills",
                 "vba_checking")

    def __init__(self):
        self.pieces, self.last_seq = {}, None
        self.priority, self.echo, self.serial = "bulk", False, False
        self.t_first = time.monotonic()
        self.calls = 0
        self.done_sent = False
        self.cache_bytes = 0
        self.envs = set()
        self.touched = time.monotonic()
        self.client = None
        self.primer = []
        self.addins = ()
        self.source = {}
        self.excel_errors = 0
        self.deadline_kills = 0
        self.vba_checking = None


class Slot:
    """One engine worker in the pool."""

    def __init__(self, name, mt, state, root, log_dir, exe, addins=(), serial=None):
        self.name, self.mt = name, mt
        self.addins = tuple(addins)  # add-in files this worker's Excel opens (an environment variant); () for none
        self.proc = engine.WorkerProcess(root, name, mt=mt, log_dir=log_dir, exe=exe, addins=self.addins)
        self.state = "new"          # new, idle, busy, down
        self.serial = (mt == 0) if serial is None else serial   # the serial worker: takes serial requests
        self.hello = None
        self.batches = 0
        self.calls = 0
        self.crashes = 0
        self.restarts = 0
        self.since = {"time": time.time(), "calls": 0, "batches": 0}   # since this Excel started
        self.attempts = collections.deque()      # time.time() of each restart or failed start (the hourly cap)
        self.retry_at = 0.0
        self.down_reason = None
        self.down_since = None
        self.capped_noted = False
        self.running = None                      # "bulk", "interactive", "serial" while busy
        self.suspect_batch = False               # the batch it was last given is crash-suspect or isolated (set at dispatch)
        self.isolation = False                   # the one worker that runs suspect and isolated calls
        self.generation = 0                      # bumped whenever the slot's worker process is taken over/restarted
        self.replaced_reason = None              # error code for an in-flight batch whose worker was replaced


class Broker:
    def __init__(self, options):
        self.options = options
        require_own_state(options.state)
        self.state_dir = options.state.resolve()
        self.loop = None
        self.batcher = batcher.Batcher()
        self.batcher.known_bad = self.known_deadline_call
        self.admission = load_admission(options.admission)
        self.requests = {}
        self.slots = []
        self.executor = ThreadPoolExecutor(max_workers=48, thread_name_prefix="engine")
        self.vba_decode = asyncio.Semaphore(1)
        self.batch_no = 0
        self.stopping = False
        self.cache_bytes = 0
        self.counters = {"calls": 0, "batches": 0, "requests": 0, "refused": 0, "errors": 0}
        self.crash_counts = {}
        self.dropped_isolated = []               # the old whole-function list, dropped at load (2026-12-19)
        self.poisoned = {}                       # (origin, rid) -> wall-clock expiry (crash/excel-error quarantine)
        self.poisoned_deadlines = {}             # (origin, rid) -> {"until": float, "detail": str}
        self.crash_times = {}                    # function -> times of calls that crashed Excel alone (the budget)
        self.deadline_content = {}               # call content key -> wall-clock expiry (dc-ene5j: refuse a slow call by content)
        self.deadline_times = {}                 # function -> times of calls killed at their deadline alone (its own budget)
        registry = getattr(options, "registry", None)
        self.registry = set(STATE_SENSITIVE if registry is None else [] if registry == ["none"] else registry)
        self.leak_every = getattr(options, "leak_every", 100)
        self.recent = collections.deque()       # (group, ty, v) of recent scalar answers, for the fresh-Excel sample
        self.recent_calls = 0
        self.leak_counter = 0
        self.pending_checks = collections.deque()
        self.leak_checks = {"checked": 0, "differences": 0, "skipped": 0}
        self.last_fresh = time.time()          # the last check that passed, or that was given up for the day
        self.last_fresh_try = 0.0
        self.fresh_failures = 0
        self.fresh_running = False
        self.build_changed = False
        self.started = time.time()
        self.machine = socket.gethostname()
        self.cpu = None
        self.conns = []
        self.last_answer = None
        self.last_isolated_dispatch = 0.0
        self.last_stall_recovery = None            # (monotonic time, calls failed, worker name)
        self.last_health = 0.0
        self.last_costs_save = time.monotonic()
        self.costs_saved = None
        self.isolated_dirty = False
        self.build_saved = False
        self.storage = logs.StorageHealth()

    def opt(self, name, default):
        value = getattr(self.options, name, None)
        return default if value is None else value

    # ---- setup ------------------------------------------------------------------------
    def prepare(self):
        for name in ("log", "excel"):
            (self.state_dir / name).mkdir(parents=True, exist_ok=True)
        # dc-lbq7e: the event loop never waits on a disk: logs and diagnostics are written by one background thread.
        self.io = logs.BackgroundWriter()
        self.batch_log = logs.BatchLog(self.state_dir / "log", self.storage, background=True)
        self.waits = logs.WaitsLog(self.state_dir / "log" / "waits.jsonl", self.storage, self.io)
        self.crash_log = logs.LineLog(self.state_dir / "crash-list.jsonl", self.storage, self.io)
        self.deadline_log = logs.LineLog(self.state_dir / "deadline-list.jsonl", self.storage, self.io)
        self.leakage_log = logs.LineLog(self.state_dir / "log" / "leakage.jsonl", self.storage, self.io)
        self.envs = logs.EnvLog(self.state_dir / "envs.jsonl", self.storage, self.io)
        self.load_persisted()

    def load_persisted(self):
        """Isolated functions (with their crash counts) and learnt costs survive a restart."""
        try:
            data = json.loads((self.state_dir / "isolated.json").read_text(encoding="ascii"))
            if "patterns" in data:
                self.batcher.isolate.update(data.get("isolated", []))
                self.batcher.load_patterns(data["patterns"])
            else:
                # The list before call patterns isolated whole functions after two crashes in any batch (32 by
                # 2026-12-19, ABS among them). It is dropped; the patterns come from the recorded single calls.
                self.dropped_isolated = sorted(data.get("isolated", []))
                self.seed_patterns()
            self.crash_counts.update({k: int(v) for k, v in data.get("crash_counts", {}).items()})
            raw_poisoned = data.get("poisoned_requests", [])
            if isinstance(raw_poisoned, list):
                for item in raw_poisoned:
                    if (isinstance(item, list) and len(item) == 3 and isinstance(item[2], (int, float))
                            and item[2] > time.time()):
                        self.poisoned[(str(item[0]), str(item[1]))] = float(item[2])
            for item in data.get("poisoned_deadlines", []):
                if (isinstance(item, list) and len(item) == 4 and isinstance(item[2], (int, float))
                        and item[2] > time.time()):
                    self.poisoned_deadlines[(str(item[0]), str(item[1]))] = {
                        "until": float(item[2]), "detail": str(item[3]),
                    }
        except (OSError, ValueError):
            pass
        try:
            costs = json.loads((self.state_dir / "costs.json").read_text(encoding="ascii"))
            self.batcher.costs.update({k: float(v) for k, v in costs.items()})
            self.costs_saved = dict(self.batcher.costs)
        except (OSError, ValueError):
            pass

    def seed_patterns(self):
        """Quarantine the patterns of the single calls recorded in crash-list.jsonl and deadline-list.jsonl."""
        for name, reason in (("crash-list.jsonl", "crashed"), ("deadline-list.jsonl", "deadline")):
            try:
                lines = (self.state_dir / name).read_text(encoding="utf-8", errors="replace").splitlines()
            except OSError:
                continue
            for line in lines:
                try:
                    record = json.loads(line)
                except ValueError:
                    continue
                f, k, args = record.get("function"), record.get("k"), record.get("args")
                if not isinstance(f, str) or not isinstance(k, str) or not isinstance(args, list) or not args:
                    continue
                group = {"f": f, "k": k, "n": 1, "v": args}
                for key in ("x", "spill"):
                    if key in record:
                        group[key] = record[key]
                try:
                    if protocol.group_width(group) != len(args):
                        continue
                    self.batcher.quarantine(group, reason, str(record.get("utc", "")))
                except (ValueError, KeyError, TypeError, IndexError):
                    continue
        self.isolated_dirty = True

    def save_isolated(self):
        data = {"isolated": sorted(self.batcher.isolate), "patterns": self.batcher.patterns,
                "crash_counts": self.crash_counts,
                "poisoned_requests": [[o, r, until] for (o, r), until in self.poisoned.items()],
                "poisoned_deadlines": [[o, r, info["until"], info["detail"]]
                                       for (o, r), info in self.poisoned_deadlines.items()]}
        self.isolated_dirty = False
        self.write_diagnostic("isolated.json", json.dumps(data))

    def save_costs(self, force=False):
        if self.batcher.costs != self.costs_saved or force:
            text = json.dumps({k: round(v, 3) for k, v in self.batcher.costs.items()})
            self.costs_saved = dict(self.batcher.costs)
            self.write_diagnostic("costs.json", text)

    def write_diagnostic(self, name, text, wait=False):
        """Queue the write for the diagnostics thread (the newest text per name wins); `wait` writes here, for
        start-up and shutdown. Returns whether the write is known to have succeeded."""
        io = getattr(self, "io", None)
        if wait or io is None:
            return self.storage.attempt(name, logs.write_atomic, self.state_dir / name, text)
        io.post(name, lambda: self.storage.attempt(name, logs.write_atomic, self.state_dir / name, text))
        return True

    def restart_wait(self):
        """How long the loop waits for a worker to start or restart: past the worker's own limit (startup + 30 s)."""
        return self.opt("restart_wait_seconds", 60 + 30 + RESTART_WAIT_SLACK)

    async def bounded(self, seconds, function, *args):
        """Run a blocking worker call on the executor and wait at most `seconds` for it (dc-lbq7e). A call that is
        still stuck is left to its thread; the caller sees TimeoutError and the event loop is never held."""
        future = self.loop.run_in_executor(self.executor, function, *args)
        try:
            return await asyncio.wait_for(future, seconds)
        except asyncio.TimeoutError:
            raise engine.WorkerTimeout(f"{getattr(function, '__name__', 'worker call')} still running after {seconds:.0f}s") from None

    async def kill_proc(self, proc):
        """Kill a worker and its Excel without waiting past KILL_WAIT_SECONDS; a stuck kill is logged and dropped."""
        try:
            return await self.bounded(self.opt("kill_wait_seconds", KILL_WAIT_SECONDS), proc.kill)
        except engine.WorkerTimeout as error:
            self.log_event("kill-abandoned", detail=str(error)[:200])
            return None
        except Exception:
            return None

    def cpu_name(self):
        try:
            out = subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-Command",
                                  "(Get-CimInstance Win32_Processor | Select-Object -First 1).Name"],
                                 capture_output=True, text=True, timeout=30, creationflags=subprocess.CREATE_NO_WINDOW)
            return out.stdout.strip()
        except Exception:
            return None

    def stage_worker(self):
        """Run the workers from a copy of the build, so a rebuild never meets a locked executable."""
        import shutil
        source = engine.WORKER_EXE.parent
        dll = source / "excel-worker.dll"
        tag = hashlib.sha1(f"{dll.stat().st_mtime_ns}:{dll.stat().st_size}".encode()).hexdigest()[:10]
        target = self.state_dir / "bin" / tag
        if not (target / "excel-worker.exe").exists():
            shutil.copytree(source, target, dirs_exist_ok=True)
        return target / "excel-worker.exe"

    async def start_pool(self):
        self.worker_exe = getattr(self.options, "worker_command", None) or self.stage_worker()
        if not getattr(self.options, "worker_command", None) and hasattr(self.admission, "vba_worker"):
            self.admission.vba_worker = self.worker_exe
        self.cpu = await self.loop.run_in_executor(self.executor, self.cpu_name)
        count = self.options.workers
        for i in range(count):
            mt = WORKER_MT[i] if i < len(WORKER_MT) else 0
            slot = Slot(f"w{i + 1}", mt, self.state_dir, self.state_dir / "excel", self.state_dir / "excel" / "worker-logs", self.worker_exe,
                        serial=(i == SERIAL_WORKER))
            slot.proc.sweep_leftovers = self.opt("sweep_orphans", True)
            self.slots.append(slot)
        # Environment variants: one more worker per --addin-worker, its Excel with those add-in files open
        # (read-only, from Excel's library folder). It takes only requests that ask for exactly that set.
        for n, spec in enumerate(self.opt("addin_workers", []) or []):
            addins = tuple(sorted(a.strip().upper() for a in spec.split("+") if a.strip()))
            slot = Slot(f"x{n + 1}", 0, self.state_dir, self.state_dir / "excel", self.state_dir / "excel" / "worker-logs",
                        self.worker_exe, addins=addins, serial=False)
            slot.proc.sweep_leftovers = self.opt("sweep_orphans", True)
            self.slots.append(slot)
        # Suspect and isolated calls run on the last non-serial worker only, so their crashes never take the
        # shared workers down. A pool with a single such worker has no other choice.
        plain = [s for s in self.slots if not s.serial and not s.addins]
        if len(plain) > 1:
            plain[-1].isolation = True
            plain[-1].proc.vba_isolated = True
        await asyncio.gather(*(self.start_slot(s, initial=True) for s in self.slots))

    def new_process(self, slot):
        proc = engine.WorkerProcess(slot.proc.root, slot.name, mt=slot.mt, log_dir=slot.proc.log_dir, exe=slot.proc.exe,
                                    addins=slot.addins, vba_isolated=slot.isolation)
        proc.sweep_leftovers = slot.proc.sweep_leftovers
        return proc

    async def start_slot(self, slot, initial=False, counted=True):
        """Start the slot's worker.  The first start of a broker is free; every later start counts against the
        hourly cap, and a failed start (even the first) leaves the worker down until the next cool-down window."""
        if not initial and counted:
            slot.attempts.append(time.time())
        try:
            hello = await self.bounded(self.restart_wait(), slot.proc.start)
        except Exception as error:
            if isinstance(error, engine.WorkerTimeout):
                await self.kill_proc(slot.proc)
            if initial:
                slot.attempts.append(time.time())
            self.mark_down(slot, str(error))
            return False
        self.adopt_hello(slot, hello)
        return True

    # ---- self-healing -----------------------------------------------------------------
    def window_attempts(self, slot):
        cutoff = time.time() - self.opt("restart_window", RESTART_WINDOW)
        while slot.attempts and slot.attempts[0] < cutoff:
            slot.attempts.popleft()
        return len(slot.attempts)

    def cap_reached(self, slot):
        return self.window_attempts(slot) >= self.opt("restart_cap", RESTART_CAP)

    def mark_down(self, slot, reason):
        """The worker stays down until its cool-down passes; the status and the waits log say why."""
        now = time.time()
        slot.state = "down"
        slot.running = None
        slot.down_reason = str(reason)[:300]
        slot.down_since = now
        slot.retry_at = now + self.opt("cooldown", HEAL_COOLDOWN)
        self.waits.add("worker-down", worker=slot.name, seconds=0.0, detail=slot.down_reason[:300])
        self.log_event("worker-down", worker=slot.name, detail=slot.down_reason, retry_after=round(slot.retry_at, 1))

    def heal(self):
        """Called every tick: a down worker is started again after its cool-down, within the hourly cap."""
        trigger = self.state_dir / "heal-now"
        now = time.time()
        if trigger.exists():
            trigger.unlink(missing_ok=True)
            for slot in self.slots:
                if slot.state == "down":
                    slot.attempts.clear()
                    slot.retry_at = 0.0
                    slot.capped_noted = False
        window = self.opt("restart_window", RESTART_WINDOW)
        for slot in self.slots:
            if slot.state != "down" or now < slot.retry_at:
                continue
            if self.cap_reached(slot) and any(s.state in ("idle", "busy", "new") for s in self.slots):
                slot.retry_at = slot.attempts[0] + window
                when = time.strftime("%H:%M:%SZ", time.gmtime(slot.retry_at))
                slot.down_reason = (f"restart cap reached ({self.opt('restart_cap', RESTART_CAP)} per {int(window // 60)} min); "
                                    f"next attempt after {when}; last: {(slot.down_reason or '')[:120]}")
                if not slot.capped_noted:
                    slot.capped_noted = True
                    self.waits.add("worker-down", worker=slot.name, seconds=0.0, detail=slot.down_reason[:300])
                    self.log_event("worker-capped", worker=slot.name, detail=slot.down_reason)
                continue
            slot.capped_noted = False
            slot.state = "new"
            asyncio.create_task(self.heal_slot(slot))

    async def heal_slot(self, slot):
        await self.kill_proc(slot.proc)
        slot.proc = self.new_process(slot)
        slot.restarts += 1
        ok = await self.start_slot(slot)
        self.log_event("worker-healed" if ok else "worker-heal-failed", worker=slot.name)
        if ok:
            slot.down_reason = None
        self.kick()

    def adopt_hello(self, slot, hello):
        env = dict(hello["env"])
        if self.cpu:
            env["cpu"] = self.cpu
        # The worker computed env_id without the broker's CPU name; keep its id so answers and worker agree.
        self.envs.add(hello["env_id"], env, {"worker": slot.name})
        slot.hello = hello
        slot.since = {"time": time.time(), "calls": 0, "batches": 0}
        slot.state = "idle"
        self.log_event("worker-up", worker=slot.name, pid=hello["pid"], env=hello["env_id"], restart=hello.get("restart", False))

    def log_event(self, event, **data):
        self.batch_log.write({"kind": "event", "event": event, **data})

    # ---- connections ------------------------------------------------------------------
    async def serve(self, conn):
        self.conns.append(conn)
        conn.task = asyncio.create_task(conn.writer_loop())
        reader = protocol.FrameReader()
        try:
            while not conn.closed:
                data = await conn.reader.read(1 << 20)
                if not data:
                    break
                conn.last_rx = time.monotonic()
                for kind, body in reader.feed(data):
                    await self.on_frame(conn, kind, body)
        except (ConnectionError, OSError, ValueError):
            pass
        finally:
            conn.close()
            if conn in self.conns:
                self.conns.remove(conn)

    async def on_frame(self, conn, kind, body):
        if kind == protocol.HELLO:
            if getattr(conn, "token", None) is not None and body.get("token") != conn.token:
                conn.send(protocol.ERROR, {"code": "auth"}, True)
                conn.close()
                return
            conn.compress = bool(body.get("compress", conn.compress))
            if getattr(conn, "token", None) is not None and body.get("name"):
                # A local client is known by its name, so a reconnect with the same name resumes its requests.
                conn.origin = "tcp:" + str(body["name"])[:40]
                conn.source.update(protocol.client_origin({"client": body["name"], "lane": body.get("lane")}))
            conn.send(protocol.HELLO, {"v": protocol.VERSION, "server": self.machine,
                                       "sweep": True, "envs": {k: v["env"] for k, v in self.envs.known.items()}}, True)
        elif kind == protocol.SUBMIT:
            await self.on_submit(conn, body)
        elif kind == protocol.PING:
            conn.send(protocol.PONG, body, True)
        elif kind == protocol.PONG:
            if isinstance(body, dict) and "sock" in body:
                conn.relay_socket = bool(body["sock"])      # a relay says whether its lane socket still exists
        elif kind == protocol.WAIT:
            self.waits.add(body.get("kind", "client-timeout") if body.get("kind") in logs.WAIT_KINDS else "client-timeout",
                           origin=conn.origin, reason=str(body.get("reason"))[:200], seconds=float(body.get("seconds", 0)),
                           lane=str(body.get("lane"))[:80])
        elif kind == protocol.CANCEL:
            pass

    async def on_submit(self, conn, body):
        rid, seq = body["id"], body["seq"]
        key = (conn.origin, rid)
        deadline_poison = self.poisoned_deadlines.get(key)
        if deadline_poison is not None and deadline_poison["until"] > time.time():
            conn.send(protocol.ERROR, self.tag({"id": rid, "code": "excel-deadline",
                                                 "detail": deadline_poison["detail"]}, body.get("c")), True)
            return
        if self.poisoned.get(key, 0) > time.time():
            conn.send(protocol.ERROR, self.tag({"id": rid, "code": "excel-crashed",
                                                 "detail": self.poison_detail(key)}, body.get("c")), True)
            return
        req = self.requests.get(key)
        if req is not None and req.vba_checking is not None:
            await req.vba_checking.wait()
            return await self.on_submit(conn, body)
        if req is None:
            req = self.requests[key] = Request()
            req.client = body.get("c")
            req.source = dict(getattr(conn, "source", {}))
            if req.source.get("transport") == "relay":
                if isinstance(req.client, str) and req.client.startswith("v1:"):
                    req.source.update(transport="file", client="v1-file")
                else:
                    req.source.update(protocol.client_origin(body.get("origin")))
                    if "client" not in req.source and req.client is not None:
                        req.source["client"] = str(req.client)[:80]
            self.counters["requests"] += 1
            opts = body.get("opts") or {}
            req.echo = bool(opts.get("echo"))
            req.serial = opts.get("order") == "serial"
            req.primer = opts.get("primer") or []
            req.addins = tuple(sorted(str(a).upper() for a in (opts.get("addins") or [])))
            total = opts.get("calls", 0)
            req.priority = opts.get("priority") or ("interactive" if 0 < total <= batcher.INTERACTIVE_CALLS else "bulk")
        req.touched = time.monotonic()
        if body.get("last"):
            req.last_seq = seq
        existing = req.pieces.get(seq)
        if existing is not None:
            # The client resent an unanswered piece (reconnect): rebind, replay what exists, never re-evaluate.
            existing.conn = conn
            req.client = body.get("c", req.client)
            for frame in existing.frames:
                self.send_answer(conn, self.tag(dict(frame), req.client), existing)
            if existing.fail is not None:
                code, detail = existing.fail
                conn.send(protocol.ERROR, self.tag({"id": rid, "seq": seq, "code": code, "detail": detail},
                                                   req.client), True)
            if req.done_sent and body.get("last"):
                conn.send(protocol.DONE, self.tag({"id": rid, "calls": req.calls, "envs": sorted(req.envs), "seconds": 0.0,
                                                   "replayed": True}, req.client), req.priority == "interactive")
            else:
                self.maybe_done(key, req)
            return
        groups = body["groups"]
        vba = any(protocol.is_vba_group(g) for g in [*groups, *req.primer])
        try:
            if vba:
                if (seq != 0 or body.get("last") is not True or req.pieces or req.primer or req.addins
                        or req.echo or req.serial or req.priority == "sweep" or len(groups) != 1):
                    raise ValueError("VBA requires one case in one frame without echo, serial mode, add-ins, primers or sweep")
                if not any(s.isolation and s.state in ("idle", "busy") for s in self.slots):
                    raise ValueError("no VBA isolation worker is available")
            if req.priority == "sweep" and (req.addins or req.primer):
                raise ValueError("sweep requests cannot use add-ins or primers")
            if vba:
                req.vba_checking = asyncio.Event()
                try:
                    async with self.vba_decode:
                        await asyncio.get_running_loop().run_in_executor(self.executor, self.admission.check, groups[0])
                finally:
                    req.vba_checking.set()
                    req.vba_checking = None
            else:
                for group in [*groups, *(req.primer if seq == 0 else [])]:
                    self.admission.check(group)
        except ValueError as error:
            self.counters["refused"] += 1
            function = protocol.VBA_FUNCTION if vba else groups[0]["f"] if groups else None
            self.waits.add("refused-kind", origin=conn.origin, function=function,
                           seconds=0.0, detail=str(error)[:200])
            piece = batcher.Piece(conn, rid, seq, [] if vba else groups, bool(body.get("last")), req.priority)
            piece.done, piece.fail = True, ("refused", str(error))
            req.pieces[seq] = piece
            conn.send(protocol.ERROR, self.tag({"id": rid, "seq": seq, "code": "refused", "detail": str(error)}, req.client), True)
            self.maybe_done(key, req)
            return
        if req.addins and not any(s.addins == req.addins for s in self.slots):
            detail = "no worker has exactly these add-ins open: " + "+".join(req.addins)
            piece = batcher.Piece(conn, rid, seq, groups, bool(body.get("last")), req.priority)
            piece.done, piece.fail = True, ("refused", detail)
            req.pieces[seq] = piece
            conn.send(protocol.ERROR, self.tag({"id": rid, "seq": seq, "code": "refused", "detail": detail}, req.client), True)
            self.maybe_done(key, req)
            return
        if req.addins and (req.serial or req.primer):
            detail = "serial order is not served by an add-in environment"
            piece = batcher.Piece(conn, rid, seq, groups, bool(body.get("last")), req.priority)
            piece.done, piece.fail = True, ("refused", detail)
            req.pieces[seq] = piece
            conn.send(protocol.ERROR, self.tag({"id": rid, "seq": seq, "code": "refused", "detail": detail}, req.client), True)
            self.maybe_done(key, req)
            return
        serial = not req.addins and (req.serial or any(g["f"] in self.registry for g in groups))
        piece = batcher.Piece(conn, rid, seq, groups, bool(body.get("last")), req.priority, req.echo, serial)
        piece.addins = req.addins
        piece.source = req.source
        if req.client is not None:
            piece.fair = f"{conn.origin}/{req.client}"          # clients behind one relay share fairly, too
        if serial and seq == 0:
            piece.primer = [dict(g, p=True) for g in req.primer]
        req.pieces[seq] = piece
        req.calls += piece.calls
        self.batcher.add_piece(piece)
        self.kick()

    # ---- dispatch ---------------------------------------------------------------------
    def kick(self):
        self.expire_sweeps()
        # Serial work goes to the serial worker, in order; while any waits, ordinary batches keep off that worker.
        if self.batcher.serial_pending():
            serial_slots = [s for s in self.slots if s.serial and not s.addins and s.state != "down"]
            if not serial_slots:
                while self.batcher.serial_pending():
                    batch = self.batcher.next_serial_batch()
                    self.fail_batch(batch, "worker-down", "no serial worker is up")
            else:
                slot = next((s for s in serial_slots if s.state == "idle"), None)
                if slot is not None:
                    batch = self.batcher.next_serial_batch()
                    slot.state = "busy"
                    slot.running = "serial"
                    slot.suspect_batch = False
                    asyncio.create_task(self.run_batch(slot, batch))
        # Pinned work (an add-in environment) goes only to the worker with exactly that environment.
        for slot in self.slots:
            if slot.addins and slot.state == "idle" and self.batcher.pinned_pending(slot.addins):
                batch = self.batcher.next_pinned_batch(slot.addins)
                slot.state = "busy"
                slot.running = "interactive" if batch.interactive else "bulk"
                slot.suspect_batch = False
                asyncio.create_task(self.run_batch(slot, batch))
        keep_free = self.batcher.serial_pending()
        reserve = self.opt("reserve", RESERVE_WORKERS)
        while self.batcher.has_work():
            interactive = not self.batcher.interactive.empty()
            idle = [s for s in self.slots if s.state == "idle" and not s.addins and not (keep_free and s.serial)]
            if not interactive:
                # Bulk never fills the last `reserve` workers: interactive questions always find one free.
                up = [s for s in self.slots if s.state in ("idle", "busy") and not s.addins]
                bulk_busy = sum(1 for s in up if s.state == "busy" and s.running in ("bulk", "sweep"))
                if len(up) > reserve and bulk_busy >= len(up) - reserve:
                    return
            # the serial worker (calculation off the thread pool) is the last choice for ordinary work
            idle.sort(key=lambda s: s.serial)
            if not idle:
                if self.slots and not any(not s.addins and s.state != "down" for s in self.slots):
                    self.fail_all("no worker without add-ins is up")
                return
            slot, batch = None, None
            isolation = self.isolation_slot()
            for candidate in idle:
                batch = self.batcher.next_batch(allow_isolated=candidate is isolation, allow_vba=candidate.isolation,
                                                suspect_due=self.suspect_due())
                if batch is not None:
                    slot = candidate
                    break
            if batch is None:
                return
            slot.state = "busy"
            slot.running = "interactive" if batch.interactive else "serial" if batch.serial else "bulk"
            slot.suspect_batch = bool(batch.slices) and all(sl.item.suspect for sl in batch.slices)
            if all(sl.item.suspect for sl in batch.slices):
                self.last_isolated_dispatch = time.monotonic()
            asyncio.create_task(self.run_batch(slot, batch))
        self.run_pending_checks()
        self.dispatch_sweeps(reserve)
        self.maybe_recycle()

    def expire_sweeps(self):
        cutoff = time.monotonic() - SWEEP_QUEUE_SECONDS
        expired = {(piece.origin, piece.rid) for piece, _, _ in self.batcher.waiting()
                   if piece.priority == "sweep" and piece.t_received <= cutoff}
        for key in expired:
            request = self.requests.get(key)
            # dc-9mb8a: a request already being served (a piece dispatched or answered) is never expired
            # as a whole: expiry is for requests that never started while foreground work waits.
            if request is not None and any(p.t_dispatched is not None or p.frames or p.done
                                           for p in request.pieces.values()):
                continue
            self.batcher.discard_request(key[1], origin=key[0])
            for piece in request.pieces.values() if request else ():
                self.fail_piece(piece, "sweep-deferred", "sweep yielded after waiting for an Excel worker")
            if request is not None and self.requests.pop(key, None) is not None:
                self.cache_bytes -= request.cache_bytes

    def dispatch_sweeps(self, reserve):
        plain = [slot for slot in self.slots if not slot.addins and slot.state in ("idle", "busy")]
        if not plain or self.batcher.serial_pending():
            return
        foreground_idle = (not self.batcher.has_work()
                           and all(slot.state != "busy" or slot.running == "sweep" for slot in self.slots))
        if not foreground_idle:
            return
        cap = self.opt("sweep_workers", 1)
        busy = sum(slot.state == "busy" and slot.running == "sweep" for slot in plain)
        idle = sum(slot.state == "idle" for slot in plain)
        available = min(cap - busy, idle - min(reserve, len(plain) - 1))
        isolation = self.isolation_slot()
        for slot in sorted(plain, key=lambda slot: slot.serial):
            if available <= 0:
                break
            if slot.state != "idle":
                continue
            batch = None
            if slot.serial and self.batcher.sweep_serial:
                batch = self.batcher.next_serial_batch(sweep=True)
            if batch is None:
                batch = self.batcher.next_batch(allow_isolated=slot is isolation, sweep_queue=self.batcher.sweep,
                                                suspect_due=self.suspect_due())
            if batch is not None:
                slot.state = "busy"
                slot.running = "sweep"
                slot.suspect_batch = bool(batch.slices) and all(sl.item.suspect for sl in batch.slices)
                available -= 1
                if all(sl.item.suspect for sl in batch.slices):
                    self.last_isolated_dispatch = time.monotonic()
                asyncio.create_task(self.run_batch(slot, batch))


    def suspect_due(self):
        """The isolation worker runs ordinary calls first; suspect work gets its turn once this long has passed
        since the last suspect batch, so it is never starved."""
        return time.monotonic() - self.last_isolated_dispatch >= self.opt("isolation_turn_seconds", ISOLATION_TURN_SECONDS)

    def isolation_slot(self):
        """Keep isolated work on one compatible worker. Substitute while the primary is unavailable."""
        primary = next((s for s in self.slots if s.isolation), None)
        # dc-7gy10: suspect batches run one at a time. While any worker runs one, it stays "the" isolation worker
        # (a substitute, or the primary), so no second worker is handed isolated work.
        running = next((s for s in self.slots if s.state == "busy" and s.suspect_batch and not s.addins), None)
        if running is not None:
            return running
        if primary is not None and primary.state in ("idle", "busy"):
            return primary
        available = [s for s in self.slots if not s.addins and s.state in ("idle", "busy")]
        return min(available, key=lambda s: (s.serial, s.state != "idle"), default=primary)

    def maybe_recycle(self):
        """Staggered: at most one worker is being replaced, and never the last one that is up."""
        if any(s.state == "new" for s in self.slots):
            return
        limit_calls = getattr(self.options, "recycle_calls", RECYCLE_CALLS)
        limit_batches = getattr(self.options, "recycle_batches", RECYCLE_BATCHES)
        limit_seconds = getattr(self.options, "recycle_seconds", RECYCLE_SECONDS)
        up = [s for s in self.slots if s.state in ("idle", "busy")]
        for slot in up:
            old = (slot.since["calls"] >= limit_calls or slot.since["batches"] >= limit_batches
                   or time.time() - slot.since["time"] >= limit_seconds)
            if slot.state == "idle" and old and len(up) > 1:
                slot.state = "new"
                asyncio.create_task(self.recycle_slot(slot))
                return

    async def recycle_slot(self, slot):
        reason = dict(slot.since)
        proc = slot.proc
        gen = slot.generation
        try:
            hello = await self.bounded(self.restart_wait(), proc.recycle)
            if slot.generation != gen:
                return
            self.adopt_hello(slot, hello)
            self.log_event("recycled", worker=slot.name, after=reason)
        except Exception as error:
            if slot.generation != gen:
                return
            self.log_event("recycle-failed", worker=slot.name, detail=str(error)[:200])
            await self.restart_slot(slot)
        self.kick()

    @staticmethod
    def tag(obj, client):
        if client is not None:
            obj["c"] = client
        return obj

    def fail_all(self, detail):
        while self.batcher.has_work():
            batch = self.batcher.next_batch(allow_vba=True)
            if batch is None:
                break
            self.fail_batch(batch, "worker-down", detail)

    async def run_batch(self, slot, batch):
        calls = batch.calls
        lam = any(protocol.holds_lambda(g) for g in batch.groups)
        deadline_ms = BASE_DEADLINE_MS + max(DEADLINE_MS_PER_CALL * calls, 4 * batch.est_ms)
        if any(g["f"] not in self.batcher.costs for g in batch.groups):
            deadline_ms = max(deadline_ms, PROBE_DEADLINE_MS)        # never measured: allow a slow first batch
        if any(g["f"] in ASYNC_FUNCTIONS for g in batch.groups):
            # Their answer arrives through an async query (#GETTING_DATA until done); the worker waits for it
            # one call at a time (dc-4rsw), so allow each call its own wait.
            deadline_ms = max(deadline_ms, ASYNC_DEADLINE_MS_PER_CALL * max(1, calls))
        if batch.calls == 1 and len(batch.slices) == 1 and self.known_deadline_call(batch.groups[0]):
            self.answer_known_deadline(slot, batch)
            slot.state = "idle"
            self.kick()
            return
        confined = all(sl.item.suspect for sl in batch.slices)       # a suspect or isolated call: crashes are not the pool's
        # The budgets hold back suspect calls only: a function's ordinary calls still run (owner, 2026-12-19).
        if confined and self.over_crash_budget(batch, self.deadline_times, "deadline_budget", DEADLINE_BUDGET):
            names = ", ".join(sorted(set().union(*(protocol.budget_keys(g) for g in batch.groups))))
            self.fail_batch(batch, "excel-deadline-budget",
                            f"{names}: {self.opt('deadline_budget', DEADLINE_BUDGET)} calls ran past their deadline within "
                            f"{int(self.opt('crash_window', CRASH_WINDOW) // 60)} min; these {batch.calls} calls were not run")
            slot.state = "idle"
            self.kick()
            return
        if confined and self.over_crash_budget(batch):
            names = ", ".join(sorted(set().union(*(protocol.budget_keys(g) for g in batch.groups))))
            self.fail_batch(batch, "excel-crash-budget",
                            f"{names}: {self.opt('crash_budget', CRASH_BUDGET)} calls crashed Excel within "
                            f"{int(self.opt('crash_window', CRASH_WINDOW) // 60)} min; these {batch.calls} calls were not run")
            slot.state = "idle"
            self.kick()
            return
        message = {"groups": [*batch.primer, *batch.groups], "deadline_ms": deadline_ms, "echo": batch.echo,
                   "serial": batch.serial}
        request_keys = {(piece.origin, piece.rid) for piece in batch.pieces}
        proc = slot.proc
        gen = slot.generation
        while True:
            self.batch_no += 1
            number = self.batch_no
            message["id"] = number
            t_dispatch = time.monotonic()
            result, failure = None, None
            try:
                # the thread's own limit is deadline + 5 s plus its kill; the loop stops waiting a little after that
                result = await self.bounded(deadline_ms / 1000 + 5 + KILL_WAIT_SECONDS + RESTART_WAIT_SLACK, proc.run,
                                            message, deadline_ms / 1000 + 5)
            except engine.WorkerTimeout as error:
                failure = ("excel-timeout", str(error))
            except Exception as error:
                failure = ("worker-lost", str(error)[:300])
            t_back = time.monotonic()
            if slot.generation != gen:
                # Another path (such as stall healing) already replaced this slot's worker: do not touch
                # slot.state, slot.crashes, or restart the new healthy worker.
                if result is None or result.get("error"):
                    code = slot.replaced_reason or (failure[0] if failure else result.get("error"))
                    detail = (failure[1] if failure else result.get("detail")) or "worker restarted"
                    self.fail_batch(batch, code, detail)
                    self.log_batch(slot, number, batch, None, t_dispatch, t_back, error=code)
                else:
                    self.respond(batch, result, slot)
                    self.remember(batch, result)
                    self.log_batch(slot, number, batch, result, t_dispatch, t_back, sent=time.monotonic())
                return
            if result is None:
                break
            if proc.hello is not slot.hello:
                # The worker can recycle after an excel-error while clearing its scratch sheet.
                slot.restarts += int(proc.hello.get("restart", False))
                self.adopt_hello(slot, proc.hello)
                slot.state = "busy"
            if result.get("error") != "excel-error" or len(request_keys) != 1 or self.stopping:
                break
            key = next(iter(request_keys))
            req = self.requests.get(key)
            if req is None:
                break
            req.excel_errors += 1
            self.log_batch(slot, number, batch, None, t_dispatch, t_back, error="excel-error")
            if req.excel_errors == 1:
                continue
            self.quarantine_request(key, req, batch, slot, number, result.get("detail"))
            self.release_slot(slot, lam)
            self.kick()
            return
        restart = False
        deadline_kill = False
        if failure is None and result.get("error"):
            error = result["error"]
            detail = result.get("detail")
            if error == "fingerprint-drift-before":
                # nothing ran: give the work back to the queue
                self.batcher.requeue(batch)
                self.log_event("drift-before", worker=slot.name, detail=detail)
                await self.finish_restart(slot, expected_gen=gen)
                self.kick()
                return
            failure = (error, detail)
            restart = error in ("excel-crashed", "fingerprint-drift-after")
            deadline_kill = error == "excel-crashed" and bool(result.get("deadline"))
            if error == "excel-crashed":
                if not deadline_kill:
                    slot.crashes += 1
                if not batch.serial and not batch.addins:
                    # the batch is answered or split here, not failed: no caller retries a call that crashed Excel
                    logged_error = "excel-deadline" if deadline_kill else error
                    self.log_batch(slot, number, batch, None, t_dispatch, t_back, error=logged_error)
                    self.waits.add("excel-calc", worker=slot.name, seconds=round(t_back - t_dispatch, 3), detail=logged_error)
                    if deadline_kill:
                        self.quarantine_repeat_deadlines(slot, batch, number, detail)
                    if not batch.pieces or not all(p.done for p in batch.pieces):
                        self.on_crash(slot, batch, number, detail, confined, deadline_kill)
                    await self.finish_restart(slot, counted=not confined and not deadline_kill, expected_gen=gen)
                    self.kick()
                    return
                if deadline_kill:
                    failure = ("excel-deadline", detail)
                    now = time.time()
                    fns = sorted({g["f"] for g in batch.groups})
                    for budget_key in set().union(*(protocol.budget_keys(g) for g in batch.groups)):
                        self.deadline_times.setdefault(budget_key, []).append(now)
                    self.deadline_log.write({
                        "utc": logs.utc().isoformat(timespec="seconds"),
                        "function": fns[0] if fns else None,
                        "functions": fns if len(fns) > 1 else None,
                        "calls": batch.calls, "serial": batch.serial, "addins": list(batch.addins),
                        "worker": slot.name, "batch": number, "detail": str(detail or "")[:400],
                    })
                else:
                    # counted only: a call pattern is quarantined when a crash is pinned to one call
                    for item_f in {g["f"] for g in batch.groups}:
                        self.crash_counts[item_f] = self.crash_counts.get(item_f, 0) + 1
                    self.save_isolated()
        if failure is not None:
            self.fail_batch(batch, failure[0], failure[1])
            self.log_batch(slot, number, batch, None, t_dispatch, t_back, error=failure[0])
            self.waits.add("excel-start" if failure[0] in ("worker-lost", "excel-timeout") else "excel-calc",
                           worker=slot.name, seconds=round(t_back - t_dispatch, 3), detail=str(failure[0])[:100])
            if failure[0] in ("excel-timeout", "worker-lost"):
                await self.restart_slot(slot, counted=failure[0] != "excel-timeout")
            elif restart:
                await self.finish_restart(slot, counted=not deadline_kill, expected_gen=gen)
            else:
                self.release_slot(slot, lam)
            self.kick()
            return
        env_id = result["env_id"]
        self.respond(batch, result, slot)
        self.remember(batch, result)
        self.leak_check_maybe(slot, batch, result)
        t_sent = time.monotonic()
        t = result.get("timing", {})
        variable = sum(t.get(k) or 0 for k in ("write_ms", "calc_ms", "read_ms", "convert_ms"))
        self.batcher.learn(batch, variable or (t_back - t_dispatch) * 1000)
        slot.batches += 1
        slot.calls += calls
        slot.since["batches"] += 1
        slot.since["calls"] += calls
        self.counters["batches"] += 1
        self.counters["calls"] += calls
        self.log_batch(slot, number, batch, result, t_dispatch, t_back, sent=t_sent)
        self.release_slot(slot, lam)
        self.kick()

    def release_slot(self, slot, lam):
        """After a batch that ran in Excel: the worker takes more work, or, when the batch held a LAMBDA case
        (dc-c6431), it first gets a new Excel. A LAMBDA recursion that reaches Excel's budget leaves that Excel
        answering other questions wrongly (LOOKUP over references, MEDIAN, SMALL, AGGREGATE, ...) until it is
        replaced; see docs/research/excel-lambda-damage-2026-12-19.md. Wrong if a batch without LAMBDA leaves
        the same state."""
        if not lam or self.stopping:
            slot.state = "idle"
            return
        slot.state = "new"
        self.counters["lambda_recycles"] = self.counters.get("lambda_recycles", 0) + 1
        self.log_event("lambda-recycle", worker=slot.name)
        asyncio.create_task(self.recycle_slot(slot))

    async def recycle_after_worker_event(self, slot, proc=None, expected_gen=None):
        # The worker recycled its Excel itself (drift or crash); it announces a new hello, or a failed start.
        proc = slot.proc if proc is None else proc
        gen = slot.generation if expected_gen is None else expected_gen
        if slot.generation != gen:
            return
        try:
            hello = await self.bounded(self.restart_wait(), proc.await_restart)
            if slot.generation != gen:
                return
            self.adopt_hello(slot, hello)
        except Exception as error:
            if slot.generation != gen:
                return
            await self.kill_proc(proc)
            if slot.generation != gen:
                return
            self.mark_down(slot, str(error))

    # ---- failed requests and isolated crashes ----------------------------------------
    def poison_detail(self, key):
        until = datetime.fromtimestamp(self.poisoned[key], timezone.utc).isoformat(timespec="seconds")
        return f"Excel failed twice for this request; resubmission refused until {until}"

    def quarantine_repeat_deadlines(self, slot, batch, number, detail):
        """A request whose calls ran past the deadline a second time is quarantined with its arguments (a typed
        "excel-deadline" error for the caller, a "quarantined" row in deadline-list.jsonl), not retried on the next
        worker: Excel is slow on it, not wrong (dc-v3jbo). Only a batch owned by a single request is attributed,
        so co-batched innocent requests are never charged."""
        request_keys = {(piece.origin, piece.rid) for piece in batch.pieces}
        if len(request_keys) != 1:
            return
        key = next(iter(request_keys))
        req = self.requests.get(key)
        if req is None:
            return
        req.deadline_kills += 1
        if req.deadline_kills >= 2:
            self.quarantine_request(key, req, batch, slot, number, detail, deadline=True)

    def quarantine_request(self, key, req, batch, slot, number, detail, deadline=False):
        origin, rid = key
        until = time.time() + self.opt("poison_seconds", POISON_SECONDS)
        calls = req.calls or batch.calls
        req_fns = sorted({g["f"] for p in req.pieces.values() for g in p.groups}) or [batch.groups[0]["f"]]
        primary_fn = req_fns[0]
        record = {
            "quarantined": deadline, "calls": calls, "utc": logs.utc().isoformat(timespec="seconds"),
            "id": rid, "origin": req.source, "worker": slot.name, "batch": number,
            "failures": req.deadline_kills if deadline else req.excel_errors, "detail": str(detail or "")[:400],
            "function": primary_fn, "retry_at": until,
            "opts": {"order": "serial" if req.serial else "any", "echo": req.echo,
                     "priority": req.priority, "addins": req.addins, "primer": req.primer},
            "pieces": [{"seq": p.seq, "last": p.last, "groups": p.groups}
                       for _, p in sorted(req.pieces.items())],
        }
        if len(req_fns) > 1:
            record["functions"] = req_fns
        (self.deadline_log if deadline else self.crash_log).write(record)
        if deadline:
            now = time.time()
            kills = max(1, req.deadline_kills)
            budget_keys = set().union(*(protocol.budget_keys(g) for p in req.pieces.values() for g in p.groups)) \
                or protocol.budget_keys(batch.groups[0])
            for budget_key in budget_keys:
                self.deadline_times.setdefault(budget_key, []).extend([now] * kills)
            if batch.calls <= QUARANTINE_BATCH_CALLS and not batch.serial and not batch.addins:
                # the calls of a small batch that hung twice are the hanging pattern: later calls like them run
                # alone on the isolation worker (and fall under its budget), never in a shared batch
                utc = logs.utc().isoformat(timespec="seconds")
                for g in batch.groups:
                    for pattern in self.batcher.quarantine_calls(g, "deadline", utc):
                        self.log_event("pattern-quarantined", worker=slot.name, pattern=pattern)
                self.save_isolated()
            code = "excel-deadline"
            until_iso = datetime.fromtimestamp(until, timezone.utc).isoformat(timespec="seconds")
            msg = (f"calls of {', '.join(req_fns)} ran past the deadline twice; the request is quarantined "
                   f"(Excel is slow on it, not wrong); resubmission refused until {until_iso}")
            self.poisoned_deadlines[key] = {"until": until, "detail": msg}
            self.save_isolated()
            self.batcher.discard_request(rid, origin=origin)
            target_keys = [key]
        else:
            self.poisoned[key] = until
            self.save_isolated()
            self.batcher.discard_request(rid, origin=origin)
            code = "excel-crashed"
            msg = self.poison_detail(key)
            target_keys = [key]
        for request_key in target_keys:
            request = self.requests.get(request_key)
            if request is None:
                continue
            # A quarantined request has one terminal frame. An old DONE arriving after ERROR
            # can otherwise complete a client's immediate resubmission under the same id.
            request.done_sent = True
            connections = {piece.conn for piece in request.pieces.values() if not piece.done}
            for piece in request.pieces.values():
                self.fail_piece(piece, code, msg, notify=False)
            for conn in connections:
                conn.send(protocol.ERROR, self.tag({"id": rid, "code": code, "detail": msg}, request.client),
                          request.priority == "interactive")
            if self.requests.pop(request_key, None) is not None:
                self.cache_bytes -= request.cache_bytes
        self.counters["quarantined_requests"] = self.counters.get("quarantined_requests", 0) + 1

    def over_crash_budget(self, batch, table=None, option="crash_budget", default=CRASH_BUDGET):
        if not batch.groups:
            return False
        window = self.opt("crash_window", CRASH_WINDOW)
        budget = self.opt(option, default)
        table = self.crash_times if table is None else table
        now = time.time()
        for budget_key in set().union(*(protocol.budget_keys(g) for g in batch.groups)):
            times = table.get(budget_key, [])
            if sum(1 for t in times if now - t < window) < budget:
                return False
        return True

    def on_crash(self, slot, batch, number, detail, confined, deadline_kill=False):
        """Excel crashed on this batch. One call: that call is the answer (typed excel-crashed, with its arguments).
        Several: every item is marked suspect and goes back to run alone on the isolation worker, a lone item
        that crashes again is halved, so the crashing calls are found without the shared workers seeing them."""
        slices = batch.slices
        if batch.calls == 1 and len(slices) == 1:
            self.answer_crashed(slot, batch, number, detail, deadline_kill)
            return
        if not confined and not deadline_kill:
            for f in {g["f"] for g in batch.groups}:
                self.crash_counts[f] = self.crash_counts.get(f, 0) + 1
            self.save_isolated()
        items = []
        for sl in slices:
            item = sl.item
            if item.piece.done:
                continue
            if item.n > 1 and (len(slices) == 1 or item.suspect):
                head, tail = batcher.split_item(item, item.n // 2)
                head.suspect = tail.suspect = True
                items += [head, tail]
            else:
                item.suspect = True
                items.append(item)
        self.batcher.requeue_items(items)
        self.log_event("crash-bisect", worker=slot.name, batch=number, calls=batch.calls, items=len(items))

    @staticmethod
    def content_key(group):
        """What identifies a one-call group across request ids: function, kind, shape and argument bits."""
        return json.dumps([group["f"], group["k"], group.get("x"), bool(group.get("spill")), group["v"]], sort_keys=True)

    def known_deadline_call(self, group):
        until = self.deadline_content.get(self.content_key(group))
        return until is not None and until > time.time()

    def answer_crashed(self, slot, batch, number, detail, deadline_kill=False):
        """One call that took Excel down when run alone. A deadline kill (our watchdog) is answered as
        "excel-deadline" with its own list and budget; only an Excel fault counts as a crash."""
        reason = "excel-deadline" if deadline_kill else "excel-crashed"
        group = batch.groups[0]
        # A VBA payload is only for the worker. The broker reports the failure without reading its contents.
        answer_args = [] if protocol.is_vba_group(group) else list(group["v"])
        value = {"reason": reason, "function": group["f"], "k": group["k"], "args": answer_args,
                 "detail": str(detail or "")[:200], "worker": slot.name}
        for key in ("x", "spill"):
            if key in group:
                value[key] = group[key]
        f = group["f"]
        now = time.time()
        for budget_key in protocol.budget_keys(group):
            (self.deadline_times if deadline_kill else self.crash_times).setdefault(budget_key, []).append(now)
        if deadline_kill and group["n"] == 1:
            self.deadline_content[self.content_key(group)] = now + self.opt("poison_seconds", POISON_SECONDS)
        if not deadline_kill:
            self.crash_counts[f] = self.crash_counts.get(f, 0) + 1
        pattern = self.batcher.quarantine(group, "deadline" if deadline_kill else "crashed",
                                          logs.utc().isoformat(timespec="seconds"))
        if pattern is not None:
            value["pattern"] = pattern
            self.log_event("pattern-quarantined", worker=slot.name, pattern=pattern)
        self.save_isolated()
        record = {"utc": logs.utc().isoformat(timespec="seconds"), "function": f, "k": group["k"], "args": answer_args,
                  "worker": slot.name, "batch": number, "detail": value["detail"],
                  "id": batch.slices[0].item.piece.rid, "origin": batch.slices[0].item.piece.source}
        for key in ("x", "spill"):
            if key in group:
                record[key] = group[key]
        (self.deadline_log if deadline_kill else self.crash_log).write(record)
        self.log_event("excel-deadline-call" if deadline_kill else "excel-crashed-call", worker=slot.name, function=f, batch=number)
        result = {"env_id": (slot.hello or {}).get("env_id"), "batch": number, "groups": [{"ty": "x", "v": [value]}]}
        self.respond(batch, result, slot)
        counter = "deadline_calls" if deadline_kill else "crashed_calls"
        self.counters[counter] = self.counters.get(counter, 0) + 1

    def answer_known_deadline(self, slot, batch):
        """The same call (content, not request id) already ran past its deadline: answer it as a timeout without
        running it, so a caller that resubmits it under a fresh request id costs no Excel start (dc-ene5j)."""
        group = batch.groups[0]
        value = {"reason": "excel-deadline", "function": group["f"], "k": group["k"], "args": list(group["v"]),
                 "detail": "this call ran past its deadline earlier within the hour; not run again", "worker": slot.name}
        for key in ("x", "spill"):
            if key in group:
                value[key] = group[key]
        self.log_event("excel-deadline-known", worker=slot.name, function=group["f"])
        self.counters["deadline_known"] = self.counters.get("deadline_known", 0) + 1
        self.respond(batch, {"env_id": (slot.hello or {}).get("env_id"), "batch": 0, "groups": [{"ty": "x", "v": [value]}]}, slot)

    async def finish_restart(self, slot, counted=True, expected_gen=None):
        """The worker restarts its own Excel after a crash; that is a restart, so it counts against the hourly cap,
        except after a crash of a suspect or isolated call (the isolation worker exists to take those). The cap
        never takes the last worker that is up."""
        if expected_gen is not None and slot.generation != expected_gen:
            return
        proc = slot.proc
        gen = slot.generation if expected_gen is None else expected_gen
        if counted:
            if self.cap_reached(slot) and any(s is not slot and s.state in ("idle", "busy", "new") for s in self.slots):
                await self.kill_proc(proc)
                if slot.generation != gen:
                    return
                self.mark_down(slot, f"restart cap reached ({self.opt('restart_cap', RESTART_CAP)} per hour) after a crash")
                return
            slot.attempts.append(time.time())
        slot.restarts += 1
        await self.recycle_after_worker_event(slot, proc=proc, expected_gen=gen)

    async def restart_slot(self, slot, counted=True, old_proc=None, expected_gen=None):
        """After a missed deadline or a lost worker process: start it once more, within the cap; a failed start
        leaves it down until its cool-down passes. A restart after our own deadline watchdog or a stall
        (counted=False) is not a fault of the worker: it never counts against the cap (dc-v3jbo)."""
        if expected_gen is not None and slot.generation != expected_gen:
            return
        proc_to_kill = old_proc if old_proc is not None else slot.proc
        if expected_gen is None:
            slot.generation += 1
        gen = slot.generation
        await self.kill_proc(proc_to_kill)
        if slot.generation != gen:
            return
        if counted and self.cap_reached(slot) and any(s is not slot and s.state in ("idle", "busy", "new") for s in self.slots):
            self.mark_down(slot, f"restart cap reached ({self.opt('restart_cap', RESTART_CAP)} per hour)")
            return
        slot.restarts += 1
        slot.state = "new"
        slot.proc = self.new_process(slot)
        await self.start_slot(slot, counted=counted)

    # ---- reversed-order and fresh-Excel checks ---------------------------------------------
    def remember(self, batch, result):
        """Keep recent scalar answers (calls and their answers) for the fresh-Excel sample."""
        if (batch.serial or batch.addins or result.get("order")
                or any(g.get("spill") or protocol.is_vba_group(g) or protocol.holds_lambda(g) for g in batch.groups)):
            return
        for g, a in zip(batch.groups, result["groups"]):
            if "ity" in a:
                a = {"ty": a["ty"], "v": a["v"]}
            self.recent.append(({k: v for k, v in g.items() if k in ("f", "k", "n", "v", "x")}, a["ty"], a["v"]))
            self.recent_calls += g["n"]
        while self.recent_calls > 40000 and self.recent:
            old = self.recent.popleft()
            self.recent_calls -= old[0]["n"]

    @staticmethod
    def reversed_groups(groups):
        out = []
        for g in reversed(groups):
            width = protocol.group_width(g)
            n = g["n"]
            v = g["v"]
            reversed_v = [v[(n - 1 - i) * width + j] for i in range(n) for j in range(width)]
            r = {"f": g["f"], "k": g["k"], "n": n, "v": reversed_v}
            if "x" in g:
                r["x"] = g["x"]
            out.append(r)
        return out

    def leak_check_maybe(self, slot, batch, result, force=False):
        """One batch in `leak_every`: the same calls in reversed order on another worker, answers compared.

        A difference is a candidate for the state-sensitive registry (leakage.jsonl); no answer is changed."""
        if batch.serial or batch.interactive or batch.addins \
                or any(g.get("spill") or protocol.is_vba_group(g) or protocol.holds_lambda(g) for g in batch.groups) \
                or any(p.priority == "sweep" for p in batch.pieces):
            return
        self.leak_counter += 1
        if not force and (not self.leak_every or self.leak_counter % self.leak_every):
            return
        if len(self.pending_checks) >= 500:
            self.leak_checks["skipped"] += 1
            return
        self.pending_checks.append((slot, batch, result))

    def run_pending_checks(self):
        """Reversed-order checks run on an idle worker other than the first one, when no real work is waiting."""
        while self.pending_checks and not self.batcher.has_work() and not self.batcher.serial_pending():
            first, batch, result = self.pending_checks[0]
            other = next((s for s in self.slots if s.state == "idle" and s is not first and not s.serial), None) or \
                next((s for s in self.slots if s.state == "idle" and s is not first), None)
            if other is None:
                return
            self.pending_checks.popleft()
            other.state = "busy"
            asyncio.create_task(self.leak_check(other, first.name, batch, result))

    async def leak_check(self, other, first_worker, batch, result):
        message = {"id": -self.leak_counter, "groups": self.reversed_groups(batch.groups), "deadline_ms": 30000,
                   "echo": False, "serial": False}
        proc = other.proc
        gen = other.generation
        try:
            second = await self.bounded(40 + KILL_WAIT_SECONDS + RESTART_WAIT_SLACK, proc.run, message, 40)
        except Exception as error:
            self.log_event("leak-check-failed", worker=other.name, detail=str(error)[:200])
            if other.generation != gen:
                return
            await self.restart_slot(other)
            self.kick()
            return
        if other.generation != gen:
            return
        if second.get("error"):
            self.log_event("leak-check-error", worker=other.name, detail=second.get("error"))
            if second["error"] in ("excel-crashed", "fingerprint-drift-after", "fingerprint-drift-before"):
                await self.recycle_after_worker_event(other, proc=proc, expected_gen=gen)
            else:
                other.state = "idle"
            self.kick()
            return
        other.state = "idle"
        differences = self.compare_reversed(batch.groups, result["groups"], second["groups"], [first_worker, other.name],
                                            [result["env_id"], second["env_id"]], "reversed")
        self.leak_checks["checked"] += 1
        self.leak_checks["differences"] += differences
        self.kick()

    def compare_reversed(self, groups, first, second, workers, envs, kind):
        count = 0
        # second answers the reversed groups in the reversed order: group index k of `second` is groups[-1-k]
        n_groups = len(groups)
        for k, b in enumerate(second):
            gi = n_groups - 1 - k
            g, a = groups[gi], first[gi]
            n, width = g["n"], protocol.group_width(g)
            for i in range(n):
                j = n - 1 - i
                x = (a["ty"][i], a["v"][i])
                y = (b["ty"][j], b["v"][j])
                if x != y:
                    count += 1
                    self.leak_log({"kind": kind, "function": g["f"], "shape": g["k"], "x": g.get("x"),
                                   "args": g["v"][i * width:(i + 1) * width], "first": list(x), "second": list(y),
                                   "workers": workers, "envs": envs})
        return count

    def leak_log(self, record):
        self.leakage_log.write(record)

    async def fresh_sample(self, calls=10000, reason="daily"):
        """Run a sample of recent calls in a brand-new Excel and compare with the answers that were given."""
        if not self.recent:
            return {"calls": 0, "reason": reason}
        picked, total = [], 0
        for group, ty, v in reversed(self.recent):
            if total >= calls:
                break
            picked.append((group, ty, v))
            total += group["n"]
        proc = engine.WorkerProcess(self.state_dir / "excel", "fresh", mt=0, log_dir=self.state_dir / "excel" / "worker-logs",
                                    exe=self.worker_exe)
        try:
            hello = await self.bounded(self.restart_wait(), proc.start)
            message = {"id": 0, "groups": [g for g, _, _ in picked], "deadline_ms": 60000, "echo": False, "serial": False}
            fresh = await self.bounded(90 + KILL_WAIT_SECONDS + RESTART_WAIT_SLACK, proc.run, message, 90)
        except Exception as error:
            self.log_event("fresh-sample-failed", detail=str(error)[:200])
            return {"error": str(error)[:200]}
        finally:
            try:
                await self.bounded(KILL_WAIT_SECONDS, proc.stop)
            except Exception:
                pass
        if fresh.get("error"):
            self.log_event("fresh-sample-failed", detail=str(fresh["error"])[:200])
            return {"error": fresh["error"]}
        different = 0
        for (g, ty, v), b in zip(picked, fresh["groups"]):
            width = protocol.group_width(g)
            for i in range(g["n"]):
                x, y = (ty[i], v[i]), (b["ty"][i], b["v"][i])
                if x != y:
                    different += 1
                    self.leak_log({"kind": "fresh", "function": g["f"], "shape": g["k"], "x": g.get("x"),
                                   "args": g["v"][i * width:(i + 1) * width], "first": list(x), "second": list(y),
                                   "workers": ["pool", "fresh"], "envs": [hello["env_id"]]})
        summary = {"calls": total, "different": different, "reason": reason, "env": hello["env_id"],
                   "build": hello["env"].get("build")}
        self.log_event("fresh-sample", **summary)
        self.last_fresh = time.time()
        return summary

    # ---- answers ----------------------------------------------------------------------
    def send_answer(self, conn, frame, piece):
        env_id = frame.get("env")
        if env_id and env_id not in conn.sent_envs and env_id in self.envs.known:
            conn.sent_envs.add(env_id)
            conn.send(protocol.ENV, {"env_id": env_id, "env": self.envs.known[env_id]["env"]}, True)
        conn.send(protocol.ANSWER, frame, piece.priority == "interactive")

    def respond(self, batch, result, slot):
        self.last_answer = time.time()
        env_id = result["env_id"]
        groups = result["groups"]
        for sl in batch.slices:
            item = sl.item
            piece = item.piece
            if piece.fail:
                continue
            ag = groups[sl.merged]
            g = item.group
            width = max(1, protocol.group_width(g)) if "ity" in ag else 0
            frame_groups = []
            for s in range(0, item.n, FRAME_CALLS):
                e = min(item.n, s + FRAME_CALLS)
                fg = {"ty": ag["ty"][sl.offset + s:sl.offset + e], "v": ag["v"][sl.offset + s:sl.offset + e]}
                if protocol.is_vba_group(g):
                    fg["o"] = 0
                elif "o" in g:
                    fg["o"] = g["o"] + s
                else:
                    fg["i"] = g["i"][s:e]
                if width:
                    fg["ity"] = ag["ity"][(sl.offset + s) * width:(sl.offset + e) * width]
                    fg["iv"] = ag["iv"][(sl.offset + s) * width:(sl.offset + e) * width]
                frame_groups.append(fg)
            req = self.requests.get((piece.origin, piece.rid))
            frame = self.tag({"id": piece.rid, "seq": piece.seq, "env": env_id, "w": slot.name, "b": result["batch"],
                              "g": frame_groups}, req.client if req else None)
            if batch.serial:
                frame["order"] = "serial"
            piece.frames.append(frame)
            piece.env_ids.add(env_id)
            piece.workers.add(slot.name)
            self.send_answer(piece.conn, frame, piece)
            piece.remaining -= 1
            if piece.remaining <= 0:
                self.finish_piece(piece)

    def fail_batch(self, batch, code, detail):
        detail = str(detail)[:400]
        for piece in batch.pieces:
            self.fail_piece(piece, code, detail)

    def fail_piece(self, piece, code, detail, *, notify=True):
        if piece.done:
            return
        piece.fail = (code, detail)
        piece.remaining = 0
        self.batcher.discard_piece(piece)
        if notify:
            req = self.requests.get((piece.origin, piece.rid))
            piece.conn.send(protocol.ERROR, self.tag({"id": piece.rid, "seq": piece.seq, "code": code, "detail": detail},
                                                     req.client if req else None), piece.priority == "interactive")
        self.finish_piece(piece)
        self.counters["errors"] += 1

    def finish_piece(self, piece):
        if piece.done:
            return
        piece.done = True
        key = (piece.origin, piece.rid)
        req = self.requests.get(key)
        if req is None:
            return
        req.envs |= piece.env_ids
        for frame in piece.frames:
            req.cache_bytes += 40 + sum(len(g["ty"]) * 24 for g in frame["g"])
        self.cache_bytes += sum(40 + sum(len(g["ty"]) * 24 for g in f["g"]) for f in piece.frames)
        self.maybe_done(key, req)

    def maybe_done(self, key, req):
        if req.done_sent or req.last_seq is None:
            return
        if len(req.pieces) != req.last_seq + 1 or not all(p.done for p in req.pieces.values()):
            return
        req.done_sent = True
        elapsed = time.monotonic() - req.t_first
        piece = req.pieces[req.last_seq]
        piece.conn.send(protocol.DONE, self.tag({"id": key[1], "calls": req.calls, "envs": sorted(req.envs),
                                                 "seconds": round(elapsed, 4)}, req.client), req.priority == "interactive")
        budget = 1.0 + 10e-6 * req.calls
        queued = max(((p.t_dispatched or p.t_received) - p.t_received for p in req.pieces.values()), default=0)
        if queued > 0.25:
            self.waits.add("queue", origin=key[0], id=key[1][:8], calls=req.calls, seconds=round(queued, 3))
        if elapsed > budget:
            self.waits.add("queue" if queued > elapsed / 2 else "excel-calc", origin=key[0], id=key[1][:8], calls=req.calls,
                           seconds=round(elapsed, 3), budget=round(budget, 3))
        req.touched = time.monotonic()
        self.evict()

    def evict(self):
        wall_time = time.time()
        for key in [k for k, until in self.poisoned.items() if until <= wall_time]:
            del self.poisoned[key]
        for key in [k for k, until in self.deadline_content.items() if until <= wall_time]:
            del self.deadline_content[key]
        for key in [k for k, info in self.poisoned_deadlines.items() if info["until"] <= wall_time]:
            del self.poisoned_deadlines[key]
        now = time.monotonic()
        if self.cache_bytes < ANSWER_CACHE_BYTES and len(self.requests) < 20000:
            old = [k for k, r in self.requests.items() if r.done_sent and now - r.touched > ANSWER_CACHE_SECONDS]
        else:
            old = [k for k, r in sorted(self.requests.items(), key=lambda kv: kv[1].touched) if r.done_sent][:max(1, len(self.requests) // 4)]
        for k in old:
            r = self.requests.pop(k)
            self.cache_bytes -= r.cache_bytes

    def log_batch(self, slot, number, batch, result, t_dispatch, t_back, sent=None, error=None):
        fns = {}
        for g in batch.groups:
            fns[g["f"]] = fns.get(g["f"], 0) + g["n"]
        cells = sum(g["n"] * (protocol.group_width(g) + 1) for g in batch.groups)
        queued = max(((p.t_dispatched or p.t_dispatched) - p.t_received for p in batch.pieces if p.t_dispatched), default=0)
        t = (result or {}).get("timing", {})
        origins = {(p.origin, p.rid): p.source for p in batch.pieces}
        record = {"kind": "batch", "batch": number, "worker": slot.name, "env": (slot.hello or {}).get("env_id"),
                  "calls": batch.calls, "cells": cells, "fns": fns, "pieces": len(batch.pieces),
                  "reqs": sorted({p.rid[:8] for p in batch.pieces})[:8],
                  "requests": [{"id": rid, "origin": source} for (_, rid), source in sorted(origins.items())],
                  "ms": {"queued": round(queued * 1000, 2), "write": t.get("write_ms"), "calc": t.get("calc_ms"),
                         "read": t.get("read_ms"), "convert": t.get("convert_ms"), "fp": t.get("fingerprint_ms"), "gc": t.get("gc_pause_ms"), "total": t.get("total_ms") or round((t_back - t_dispatch) * 1000, 2),
                         "round": round((t_back - t_dispatch) * 1000, 2),
                         "sent": round(((sent or t_back) - t_back) * 1000, 2)}}
        if error:
            record["error"] = error
        self.batch_log.write(record)

    # ---- v1 local queue ---------------------------------------------------------------
    async def v1_scan(self, queue_dir):
        queue_dir = Path(queue_dir)
        (queue_dir / "in").mkdir(parents=True, exist_ok=True)
        (queue_dir / "out").mkdir(parents=True, exist_ok=True)
        seen = {}

        def listing():
            # The folder is listed on a thread of its own: on 2026-12-21 a listing of this empty
            # folder on the loop took 2,006 s and every worker and relay stood still with it.
            found = []
            for path in (queue_dir / "in").glob("*.json"):
                if len(path.stem) != 32 or path.is_symlink():
                    continue
                found.append((path, path.stat().st_mtime_ns))
            return found

        while not self.stopping:
            try:
                for path, stamp in await asyncio.to_thread(listing):
                    if seen.get(path.name) == stamp:
                        continue
                    seen[path.name] = stamp
                    asyncio.create_task(self.v1_handle(queue_dir, path))
            except OSError:
                pass
            await asyncio.sleep(0.02)

    async def v1_handle(self, queue_dir, path):
        rid = path.stem
        try:
            raw = path.read_bytes()
        except OSError:
            return
        digest = hashlib.sha256(raw).hexdigest()
        out = queue_dir / "out" / path.name
        if out.exists():
            return
        done = asyncio.Event()
        try:
            function, rows, index = self.admission.v1(raw, rid)
            frames = v1.submit_frames(rid, function, rows, index, echo=True)
            reply = v1.Reply(rid, function, rows, index, digest, self.envs.known, self.machine)
        except Exception as error:
            reply = v1.Reply(rid, None, [], None, digest, self.envs.known, self.machine)
            reply.fail("refused", str(error))
            frames = []
            self.counters["refused"] += 1
            self.waits.add("refused-kind", origin="v1-local", detail=str(error)[:200], seconds=0.0)
            done.set()
        conn = V1Conn(reply, done.set)
        conn.source = {"transport": "file", "host": self.machine, "client": "v1-file"}
        for frame in frames:
            await self.on_submit(conn, frame)
        try:
            await asyncio.wait_for(done.wait(), 900)
        except asyncio.TimeoutError:
            reply.fail("timeout")
        answer = reply.build()
        temporary = out.with_suffix(".tmp")
        with temporary.open("w", encoding="utf-8") as stream:
            json.dump(answer, stream, allow_nan=False, ensure_ascii=True)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, out)
        path.unlink(missing_ok=True)

    # ---- local TCP endpoint -----------------------------------------------------------
    async def tcp_endpoint(self):
        token = secrets.token_hex(16)

        async def accept(reader, writer):
            conn = Conn("tcp:%d" % writer.get_extra_info("peername")[1], reader, writer)
            conn.token = token
            conn.source = {"transport": "tcp", "host": self.machine}
            await self.serve(conn)

        server = await asyncio.start_server(accept, "127.0.0.1", 0)
        port = server.sockets[0].getsockname()[1]
        tmp = self.state_dir / "endpoint.json.tmp"
        tmp.write_text(json.dumps({"host": "127.0.0.1", "port": port, "token": token, "pid": os.getpid()}), encoding="ascii")
        os.replace(tmp, self.state_dir / "endpoint.json")
        return server

    # ---- main -------------------------------------------------------------------------
    def note_build(self):
        """An Excel build that differs from the last run's schedules a fresh-Excel sample once traffic exists."""
        builds = {(s.hello or {}).get("env", {}).get("build") for s in self.slots if s.hello}
        path = self.state_dir / "last-build.txt"
        previous = path.read_text(encoding="ascii").strip() if path.exists() else None
        current = ",".join(sorted(b for b in builds if b))
        self.build_changed = bool(previous) and previous != current
        self.build_saved = self.write_diagnostic(path.name, current, wait=True)

    def schedule_fresh(self):
        trigger = self.state_dir / "leak-now"
        reason = None
        if trigger.exists():
            reason = "requested"
        elif (self.recent and time.time() - self.last_fresh > FRESH_EVERY_SECONDS
                and time.time() - self.last_fresh_try >= FRESH_RETRY_SECONDS):
            reason = "daily"
        elif self.build_changed and self.recent and time.time() - self.started > 120:
            reason = "build-change"
            self.build_changed = False
        if reason and not self.fresh_running and self.recent:
            trigger.unlink(missing_ok=True)
            self.fresh_running = True
            self.last_fresh_try = time.time()

            async def run():
                failed = True
                try:
                    summary = await self.fresh_sample(reason=reason)
                    failed = "error" in summary
                    self.write_diagnostic("fresh-sample.json", json.dumps(summary))
                finally:
                    self.note_fresh(failed)
                    self.fresh_running = False
            asyncio.create_task(run())

    def note_fresh(self, failed):
        """Every failed check has cost an Excel start and its diagnostic logs: on 2026-12-24 and 25 a check that kept
        failing started about 40 Excels an hour (dc-59lfb). The next try waits, takes other calls, and after
        FRESH_TRIES failures in a row the check is over for the day."""
        if not failed:
            self.fresh_failures = 0
            return
        self.fresh_failures += 1
        self.recent.clear()
        self.recent_calls = 0
        if self.fresh_failures >= FRESH_TRIES:
            self.log_event("fresh-sample-given-up", failures=self.fresh_failures)
            self.fresh_failures = 0
            self.last_fresh = time.time()

    def broker_flags(self):
        flags = []
        cutoff = time.monotonic() - self.opt("isolation_stall_seconds", ISOLATION_STALL_SECONDS)
        if self.last_isolated_dispatch <= cutoff and any(
            isolated and piece.t_received <= cutoff for piece, _, isolated in self.batcher.waiting()
        ):
            flags.append("isolated queue stalled")
        return flags

    def broker_notes(self):
        notes = []
        recovery = self.last_stall_recovery
        if recovery is not None and time.monotonic() - recovery[0] < STALL_NOTE_SECONDS:
            notes.append(f"isolation worker restarted after a stall {time.monotonic() - recovery[0]:.0f}s ago "
                         f"({recovery[2]}; {recovery[1]} calls failed isolation-stalled)")
        return notes

    def stalled_isolated_pieces(self):
        cutoff = time.monotonic() - self.opt("isolation_fail_seconds", ISOLATION_FAIL_SECONDS)
        if self.last_isolated_dispatch > cutoff:
            return []
        return {id(piece): piece for piece, _, isolated in self.batcher.waiting()
                if isolated and piece.t_received <= cutoff}.values()

    def heal_isolation_stall(self):
        """Isolated calls that waited past the stall limit fail with a typed error; the isolation worker restarts."""
        pieces = list(self.stalled_isolated_pieces())
        if not pieces:
            return
        only_vba = all(all(protocol.is_vba_group(g) for g in piece.groups) for piece in pieces)
        slot = next((s for s in self.slots if s.isolation), None) if only_vba else self.isolation_slot()
        should_restart = slot is not None and slot.state in ("idle", "busy")
        detail = ("the isolated queue stalled; its worker was restarted, resubmit the call" if should_restart
                  else "the isolated queue stalled while its worker was unavailable, resubmit the call")
        failed = 0
        for piece in pieces:
            key = (piece.origin, piece.rid)
            request = self.requests.get(key)
            self.batcher.discard_request(piece.rid, origin=piece.origin)
            for each in request.pieces.values() if request else (piece,):
                if not each.done:
                    failed += each.remaining or 0
                    self.fail_piece(each, "isolation-stalled", detail)
            if request is not None and self.requests.pop(key, None) is not None:
                self.cache_bytes -= request.cache_bytes
        name = slot.name if slot is not None else "none"
        self.last_stall_recovery = (time.monotonic(), failed, name)
        self.last_isolated_dispatch = time.monotonic()
        self.log_event("isolation-stall-healed", worker=name, calls=failed, pieces=len(pieces))
        if should_restart:
            slot.generation += 1
            slot.replaced_reason = "isolation-stalled"
            old_proc = slot.proc
            gen = slot.generation
            slot.state = "new"
            slot.running = None
            asyncio.create_task(self.restart_after_stall(slot, old_proc, gen))
        self.kick()

    async def restart_after_stall(self, slot, old_proc=None, expected_gen=None):
        try:
            await self.restart_slot(slot, counted=False, old_proc=old_proc, expected_gen=expected_gen)
        finally:
            self.kick()

    def queue_snapshot(self):
        """Attribute each queued call to one worker for display. Shared work can dispatch elsewhere."""
        now = time.monotonic()
        isolation = self.isolation_slot()
        keep_serial = self.batcher.serial_pending()
        reserve = self.opt("reserve", RESERVE_WORKERS)
        plain_up = [s for s in self.slots if not s.addins and s.state in ("idle", "busy")]
        bulk_busy = sum(s.state == "busy" and s.running in ("bulk", "sweep") for s in plain_up)
        reserved = len(plain_up) > reserve and bulk_busy >= len(plain_up) - reserve
        workers = {s.name: {"calls": 0, "oldest": None} for s in self.slots}
        workers[None] = {"calls": 0, "oldest": None}
        functions = {}
        total = {"calls": 0, "oldest": None}
        rank = {"idle": 0, "busy": 1, "new": 2, "down": 3}

        def add(summary, calls, oldest):
            summary["calls"] += calls
            previous = summary["oldest"]
            if previous is None or oldest["age_s"] > previous["age_s"]:
                summary["oldest"] = oldest

        for piece, group, isolated in self.batcher.waiting():
            kind = "worker"
            if piece.addins:
                candidates = [s for s in self.slots if s.addins == piece.addins]
                kind = "add-in worker"
            elif piece.serial:
                candidates = [s for s in self.slots if s.serial and not s.addins]
                kind = "serial worker"
            elif protocol.is_vba_group(group):
                candidates = [s for s in self.slots if s.isolation]
                kind = "VBA isolation worker"
            elif isolated:
                candidates = [isolation] if isolation is not None else []
                kind = "isolation worker"
            else:
                candidates = [s for s in self.slots if not s.addins and not (keep_serial and s.serial)]
            slot = min(candidates, key=lambda s: (rank[s.state], s.serial, workers[s.name]["calls"]), default=None)
            if slot is None:
                reason = f"no compatible {kind}"
            elif slot.state == "down":
                reason = f"{kind} down: {slot.down_reason or 'unavailable'}"
            elif slot.state == "new":
                reason = f"{kind} starting"
            elif slot.state == "busy":
                reason = f"{kind} busy"
            elif piece.priority == "bulk" and not (piece.addins or piece.serial) and reserved:
                reason = "worker reserved for interactive requests"
            else:
                reason = "waiting for dispatch"
            function = group["f"]
            oldest = {"id": piece.rid, "function": function, "origin": piece.source, "reason": reason,
                      "age_s": max(0.0, now - piece.t_received)}
            add(total, group["n"], oldest)
            add(workers[slot.name if slot else None], group["n"], oldest)
            add(functions.setdefault(function, {"calls": 0, "oldest": None}), group["n"], oldest)
        return total, workers, functions

    def health_line(self, flags=None, notes=None):
        """One line the orchestrator's monitor reads: OK, DEGRADED or DOWN, then the facts."""
        up = [x for x in self.slots if x.state in ("idle", "busy")]
        down = [x for x in self.slots if x.state == "down"]
        starting = [x for x in self.slots if x.state == "new"]
        oldest_at = self.batcher.oldest_queued()
        oldest = 0.0 if oldest_at is None else max(0.0, time.monotonic() - oldest_at)
        flags = self.broker_flags() if flags is None else flags
        notes = self.broker_notes() if notes is None else notes
        storage_errors = self.storage.summary()
        if not up and not starting:
            word = "DOWN"
        elif down or oldest > 10 or storage_errors or flags:
            word = "DEGRADED"
        else:
            word = "OK"
        age = "never" if self.last_answer is None else f"{time.time() - self.last_answer:.0f}s ago"
        line = (f"{word} workers_up={len(up)}/{len(self.slots)} down={len(down)} starting={len(starting)} "
                f"queue_calls={self.batcher.queued_calls()} oldest_queued_s={oldest:.1f} last_answer={age} "
                f"utc={logs.utc().isoformat(timespec='seconds')}")
        if down:
            line += " | " + "; ".join(f"{x.name}: {(x.down_reason or 'down')[:100]}" for x in down)
        if storage_errors:
            line += " | writes failing: " + storage_errors
        if flags:
            line += " | BROKER: " + ", ".join(flags)
        if notes:
            line += " | note: " + ", ".join(notes)
        peers = getattr(self, "peers", None)
        if peers is not None and peers.summary():
            line += " | " + peers.summary()
            if line.startswith("OK"):
                line = "DEGRADED" + line[2:]
        return line

    def write_health(self):
        self.waits.flush()
        self.crash_log.flush()
        self.deadline_log.flush()
        self.leakage_log.flush()
        self.write_diagnostic("health.txt", self.health_line() + "\n")
        self.last_health = time.monotonic()

    def write_status(self):
        queue, workers, functions = self.queue_snapshot()
        flags = self.broker_flags()
        notes = self.broker_notes()
        isolation = self.isolation_slot()
        status = {"pid": os.getpid(), "running": True, "utc": logs.utc().isoformat(timespec="seconds"),
                  "health": self.health_line(flags, notes), "oldest_queued_s": round((queue["oldest"] or {}).get("age_s", 0), 2),
                  "oldest_queued": queue["oldest"], "queue_by_function": functions,
                  "queue_unassigned": workers[None], "broker_flags": flags, "broker_notes": notes,
                  "last_answer_utc": None if self.last_answer is None else
                  datetime.fromtimestamp(self.last_answer, timezone.utc).isoformat(timespec="seconds"),
                  "queued_calls": queue["calls"], "counters": self.counters,
                  "workers": [{"name": s.name, "state": s.state, "batches": s.batches, "calls": s.calls,
                               "queue": workers[s.name], "isolation_primary": s.isolation,
                               "isolation_active": s is isolation and s.state in ("idle", "busy"),
                               "pid": (s.hello or {}).get("pid"), "env": (s.hello or {}).get("env_id"),
                               "mt": s.mt, "crashes": s.crashes, "restarts": s.restarts,
                               "restarts_in_window": self.window_attempts(s), "running": s.running if s.state == "busy" else None,
                               "down_reason": s.down_reason if s.state == "down" else None,
                               "retry_at_utc": datetime.fromtimestamp(s.retry_at, timezone.utc).isoformat(timespec="seconds")
                               if s.state == "down" else None} for s in self.slots],
                  "relays": self.peers.snapshot() if getattr(self, "peers", None) is not None else [],
                  "isolated_functions": sorted(self.batcher.isolate),
                  "quarantined_patterns": len(self.batcher.patterns),
                  "quarantined_functions": sorted(self.batcher.pattern_functions),
                  "answer_cache_bytes": self.cache_bytes,
                  "leak_checks": self.leak_checks, "pending_leak_checks": len(self.pending_checks), "serial_registry": sorted(self.registry)}
        self.write_diagnostic("status.json", json.dumps(status))
        return status

    async def run(self):
        self.loop = asyncio.get_running_loop()
        self.state_dir.mkdir(parents=True, exist_ok=True)
        with state_lock(self.state_dir / "service.lock") as acquired:
            if not acquired:
                raise RuntimeError("Touchstone broker already owns this state directory")
            self.prepare()
            self.watchdog = LoopWatchdog(self.state_dir / "loop-stall.txt", self.opt("loop_stall_seconds", LOOP_STALL_SECONDS))
            stop = self.state_dir / "stop"
            stop.unlink(missing_ok=True)
            (self.state_dir / "run.pid").write_text(str(os.getpid()), encoding="ascii")
            tasks = []
            server = None
            try:
                if self.opt("sweep_orphans", True):
                    stopped = await self.loop.run_in_executor(self.executor, engine.stop_orphans, self.state_dir)
                    if stopped:
                        self.log_event("orphans-stopped", excel=[[pid, outcome] for pid, outcome in stopped])
                await self.start_pool()
                server = await self.tcp_endpoint()
                tasks.append(asyncio.create_task(self.v1_scan(self.options.local_queue)))
                if self.options.hosts:
                    from peers import PeerManager
                    self.peers = PeerManager(self, self.options.hosts, {"v1_queue": self.options.relay_v1_queue,
                                                                        "socket": self.options.relay_socket})
                    tasks.append(asyncio.create_task(self.peers.run()))
                self.log_event("started", pid=os.getpid(), workers=[s.name + ":" + s.state for s in self.slots])
                self.note_build()
                self.write_health()
                while not stop.exists():
                    self.watchdog.tick()
                    self.expire_sweeps()
                    self.heal_isolation_stall()
                    self.write_status()
                    self.evict()
                    self.heal()
                    self.schedule_fresh()
                    if time.monotonic() - self.last_health >= self.opt("health_seconds", HEALTH_SECONDS):
                        self.write_health()
                    if time.monotonic() - self.last_costs_save >= COSTS_SAVE_SECONDS:
                        self.last_costs_save = time.monotonic()
                        self.save_costs()
                        self.envs.flush()
                        if self.isolated_dirty or "isolated.json" in self.storage.errors:
                            self.save_isolated()
                        if "costs.json" in self.storage.errors:
                            self.save_costs(force=True)
                        if not self.build_saved:
                            self.note_build()
                    await asyncio.sleep(0.5)
            finally:
                self.stopping = True
                if server is not None:
                    server.close()
                for t in tasks:
                    t.cancel()
                for conn in list(self.conns):
                    conn.close()
                await asyncio.sleep(0.2)
                for slot in self.slots:
                    try:
                        await self.bounded(KILL_WAIT_SECONDS, slot.proc.stop)
                    except Exception:
                        pass
                self.log_event("stopped", pid=os.getpid())
                self.watchdog.stop()
                self.batch_log.close()
                self.save_costs()
                self.io.drain(10)
                stopped_at = logs.utc().isoformat(timespec="seconds")
                status = {"pid": os.getpid(), "running": False, "utc": stopped_at, "health": f"DOWN broker stopped utc={stopped_at}"}
                self.write_diagnostic("status.json", json.dumps(status), wait=True)
                self.write_diagnostic("health.txt", status["health"] + "\n", wait=True)
                self.executor.shutdown(wait=False, cancel_futures=True)
        # Wait briefly after releasing service.lock for executor threads to exit; only remove run.pid when
        # none remain alive and run.pid still names this process, so command_stop can always find a live process.
        threads = list(getattr(self.executor, "_threads", ()))
        deadline = time.monotonic() + 0.5
        for thread in threads:
            remaining = deadline - time.monotonic()
            if remaining > 0:
                thread.join(timeout=remaining)
        if all(not thread.is_alive() for thread in threads) and read_run_pid(self.state_dir) == os.getpid():
            (self.state_dir / "run.pid").unlink(missing_ok=True)


def command_start(options):
    state = options.state
    require_own_state(state)
    state.mkdir(parents=True, exist_ok=True)
    # Serialize the preflight and the detached launch so a second launcher cannot remove its files.
    with state_lock(state / "start.lock") as launching:
        if not launching:
            print("Touchstone broker start or stop already in progress")
            return
        if options.command == "ensure" and (state / "stop").exists():
            print("Touchstone broker stopped by request")
            return
        with state_lock(state / "service.lock") as available:
            if not available:
                print("Touchstone broker already running")
                return
        launch_broker(options)


def launch_broker(options):
    """Launch the broker detached on its own private desktop."""
    state = options.state
    try:
        if engine.ensure_worker_built():
            print("built the Excel worker (dotnet build -c Release)")
    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit("broker not started: " + str(error))
    for stale in ("status.json", "endpoint.json"):
        (state / stale).unlink(missing_ok=True)
    guard = HERE.parents[1] / "excel-session" / "on-private-desktop.ps1"
    run = f'py -3 "{HERE / "broker.py"}" run --state "{state}" --workers {options.workers} --local-queue "{options.local_queue}"'
    if options.hosts:
        run += " --hosts " + " ".join(options.hosts) + f' --relay-v1-queue "{options.relay_v1_queue}" --relay-socket "{options.relay_socket}"'
    run += f" --desktop {options.desktop}"
    if options.admission:
        run += f" --admission {options.admission}"
    if options.sweep_workers != 1:
        run += f" --sweep-workers {options.sweep_workers}"
    if options.registry is not None:
        run += " --registry " + " ".join(options.registry)
    run += f" --leak-every {options.leak_every}"
    if options.cooldown is not None:
        run += f" --cooldown {options.cooldown}"
    if options.restart_cap is not None:
        run += f" --restart-cap {options.restart_cap}"
    if getattr(options, "crash_budget", None) is not None:
        run += f" --crash-budget {options.crash_budget}"
    if getattr(options, "deadline_budget", None) is not None:
        run += f" --deadline-budget {options.deadline_budget}"
    for spec in getattr(options, "addin_workers", None) or []:
        run += f" --addin-worker {spec}"
    subprocess.Popen(["pwsh", "-NoProfile", "-File", str(guard), "-Command", run, "-Log", str(state / "console.log"),
                      "-GuardOut", str(state / "guard.json"), "-SessionRoot", str(state / "excel"),
                      "-DesktopName", options.desktop],
                     stdin=subprocess.DEVNULL, stdout=open(state / "guard.out", "ab"), stderr=subprocess.STDOUT,
                     creationflags=subprocess.CREATE_NO_WINDOW | subprocess.CREATE_NEW_PROCESS_GROUP)
    deadline = time.monotonic() + 120
    status = state / "status.json"
    while time.monotonic() < deadline:
        if status.exists():
            data = json.loads(status.read_text())
            if data.get("running") and any(w["state"] != "new" for w in data.get("workers", [])):
                print("touchstone broker running:", json.dumps(data["workers"]))
                return
        time.sleep(0.5)
    raise TimeoutError("broker start not confirmed; see " + str(state / "console.log"))


def format_relay(relay):
    """One status line per relay host: state since when, sessions and restarts, last frame, why it last dropped."""
    line = (f"relay {relay['host']}: {relay['state'].upper()} since {relay['since_utc']} sessions={relay['sessions']} "
            f"restarts={relay['restarts']} last_frame={relay['last_rx_utc'] or 'never'}")
    if relay["state"] != "up":
        line += f" retry_in={relay['retry_in_s']}s"
    return line + f" | {relay['reason']}"


def command_status(options):
    """One line: OK, DEGRADED or DOWN with workers, queue, oldest queued age and last answer.  --json for the rest."""
    path = options.state / "status.json"
    try:
        text = path.read_text(encoding="ascii")
        data = json.loads(text)
    except (OSError, ValueError) as error:
        print(f"DOWN no readable status.json ({error})")
        raise SystemExit(2)
    if options.json:
        print(text)
        return
    if not data.get("running"):
        print(data.get("health") or "DOWN broker stopped")
        raise SystemExit(2)
    age = (datetime.now(timezone.utc) - datetime.fromisoformat(data["utc"])).total_seconds()
    if age > 15:
        print(f"DOWN broker status is {age:.0f}s old (pid {data.get('pid')} not updating) | last: {data.get('health')}")
        raise SystemExit(2)
    print(data.get("health"))
    for relay in data.get("relays") or []:
        print(format_relay(relay))
    raise SystemExit(0 if str(data.get("health")).startswith("OK") else 1)


def process_alive(pid):
    if os.name == "nt":
        # errors="replace": tasklist's console code page can fail to decode, which left stdout None and
        # crashed `stop` before it ended the run process (2026-12-20).
        out = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH"], capture_output=True, text=True,
                             errors="replace").stdout
        return str(pid) in out
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    try:                                     # a zombie is gone for our purposes
        return Path(f"/proc/{pid}/stat").read_text().split(") ")[-1][0] != "Z"
    except OSError:
        return True


def end_process_tree(pid):
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True)
        return
    import signal
    try:
        os.kill(pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline and process_alive(pid):
        time.sleep(0.1)
    if process_alive(pid):
        os.kill(pid, signal.SIGKILL)


def read_run_pid(state):
    try:
        return int((state / "run.pid").read_text(encoding="ascii").strip())
    except (OSError, ValueError):
        return None


def end_run_process(state, grace, pid=None):
    """After the lock is free the run process may still be alive (it left it alive twice on 2026-11-25).
    Wait `grace` seconds for it to exit, then end its process tree. Returns the sentence stop prints."""
    require_own_state(state)
    pid_file = state / "run.pid"
    if pid is None:
        pid = read_run_pid(state)
    if pid is None or pid == os.getpid():
        return "touchstone broker stopped"
    deadline = time.monotonic() + grace
    while time.monotonic() < deadline and process_alive(pid):
        time.sleep(0.2)
    if not process_alive(pid):
        if read_run_pid(state) in (None, pid):
            pid_file.unlink(missing_ok=True)
        return "touchstone broker stopped"
    end_process_tree(pid)
    time.sleep(0.3)
    if process_alive(pid):
        raise RuntimeError(f"touchstone broker run process {pid} is still alive after the stop and the tree kill")
    if read_run_pid(state) in (None, pid):
        pid_file.unlink(missing_ok=True)
    return f"touchstone broker stopped; its run process {pid} outlived the stop for {grace:.0f}s and was ended"


def command_stop(options):
    require_own_state(options.state)
    deadline = time.monotonic() + 150
    grace = getattr(options, "stop_grace", STOP_GRACE_SECONDS)
    while time.monotonic() < deadline:
        with state_lock(options.state / "start.lock") as acquired:
            if acquired:
                pid = read_run_pid(options.state)
                (options.state / "stop").touch()
                while time.monotonic() < deadline:
                    seen = read_run_pid(options.state)
                    if seen is not None:
                        pid = seen
                    with state_lock(options.state / "service.lock") as stopped:
                        if stopped:
                            print(end_run_process(options.state, grace, pid=pid))
                            return
                    time.sleep(0.2)
                raise TimeoutError("stop not confirmed; no process was killed")
        time.sleep(0.2)
    raise TimeoutError("stop not requested while the broker launcher was busy")


def parse_since(text):
    if not text:
        return None
    from datetime import datetime, timedelta, timezone
    if text.endswith("m") and text[:-1].isdigit():
        return datetime.now(timezone.utc) - timedelta(minutes=int(text[:-1]))
    if text.endswith("h") and text[:-1].isdigit():
        return datetime.now(timezone.utc) - timedelta(hours=int(text[:-1]))
    if text.endswith("d") and text[:-1].isdigit():
        return datetime.now(timezone.utc) - timedelta(days=int(text[:-1]))
    return datetime.fromisoformat(text).replace(tzinfo=timezone.utc)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--stop-grace", type=float, default=STOP_GRACE_SECONDS)
    parser.add_argument("command", choices=["start", "ensure", "stop", "run", "status", "stats", "waits", "heal"])
    parser.add_argument("--state", type=Path, default=DEFAULT_STATE)
    parser.add_argument("--workers", type=int, default=3)
    parser.add_argument("--local-queue", type=Path, default=None,
                        help="the v1 file queue to serve (default: queue under --state; ~/excel-queue only after the v1 service is stopped)")
    parser.add_argument("--hosts", nargs="*", default=[])
    parser.add_argument("--relay-v1-queue", default="~/excel-queue-v2",
                        help="the v1 file queue each relay serves on its host (~/excel-queue at cutover)")
    parser.add_argument("--relay-socket", default="~/.excel-service/excel.sock")
    parser.add_argument("--sweep-workers", type=int, default=1,
                        help="maximum low-priority sweep workers while foreground work is idle (default 1)")
    parser.add_argument("--registry", nargs="*", default=None,
                        help="functions served in serial mode (default WEEKNUM; 'none' for an empty registry, to test the leak check)")
    parser.add_argument("--leak-every", type=int, default=100, help="reversed-order check on one batch in this many")
    parser.add_argument("--admission", default=None, help="module:factory of the admission plug-in")
    parser.add_argument("--desktop", default=default_desktop())
    parser.add_argument("--json", action="store_true", help="status: the full status.json instead of the one-line health")
    parser.add_argument("--cooldown", type=float, default=None, help=f"seconds a down worker waits before a restart (default {HEAL_COOLDOWN:.0f})")
    parser.add_argument("--restart-cap", type=int, default=None, help=f"restarts per worker per hour (default {RESTART_CAP})")
    parser.add_argument("--crash-budget", type=int, default=None,
                        help=f"calls of one function that may crash Excel per hour before its suspect calls are refused (default {CRASH_BUDGET})")
    parser.add_argument("--deadline-budget", type=int, default=None,
                        help=f"calls of one function that may run past their deadline per hour before its suspect calls are refused (default {DEADLINE_BUDGET})")
    parser.add_argument("--addin-worker", dest="addin_workers", action="append", default=None,
                        help="one more worker whose Excel opens these add-in files read-only (EUROTOOL.XLAM; several "
                             "joined by +); it serves only requests whose opts name exactly that set (repeatable)")
    parser.add_argument("--since", default=None, help="e.g. 24h, 7d or an ISO time")
    options = parser.parse_args()
    require_own_state(options.state)
    if options.sweep_workers < 1:
        parser.error("--sweep-workers must be positive")
    options.local_queue = options.local_queue or options.state / "queue"
    if options.command == "run":
        if not getattr(options, "worker_command", None):
            try:
                engine.ensure_worker_built()
            except (RuntimeError, OSError, subprocess.SubprocessError) as error:
                raise SystemExit("broker not started: " + str(error))
        asyncio.run(Broker(options).run())
    elif options.command in ("start", "ensure"):
        command_start(options)
    elif options.command == "stop":
        command_stop(options)
    elif options.command == "status":
        command_status(options)
    elif options.command == "heal":
        (options.state / "heal-now").touch()
        print("asked the running broker to retry its down workers now (restart caps cleared)")
    elif options.command == "stats":
        print(json.dumps(logs.stats(options.state / "log", parse_since(options.since)), indent=1))
    elif options.command == "waits":
        print(json.dumps(logs.WaitsLog.summary(options.state / "log" / "waits.jsonl", parse_since(options.since)), indent=1))


if __name__ == "__main__":
    main()
