#!/usr/bin/env python3
"""Plan rows in parallel lanes, each landed on the published `main`.

    scripts/lanes.py start [--lanes 3] [--effort high] [--model M] ...
    scripts/lanes.py status [-v] [--json]   what each lane does now; -v: its last step too
    scripts/lanes.py stop [LANE ...]        each lane finishes and lands its row, then stops
    scripts/lanes.py stop --now [LANE ...]  interrupt at once; `start` resumes the rows
    scripts/lanes.py events [-f] [-n N]     one line per step of every lane
    scripts/lanes.py log LANE [-f]          a lane's session, readable
    scripts/lanes.py unpark ROW             give a parked row back to the lanes

A lane is one process with one Git worktree. It takes a `Ready` row of the
published plan that no other lane has, reserves ids for it, and runs one agent
session on the branch `row/<ID>`, which commits there and never pushes. Then
it lands the row, one lane at a time: rebase onto the published `main`, the
full gate once (`scripts/check.sh --conformance`), push. A conflict or a
failing gate goes back to the row's session. A row that reports itself
blocked is parked on its branch and the lane takes another. Where the disk is
short, a lane clears its own build output before it takes a row, and fails only
if that is not enough.

Claude runs on the subscription. When it is used up (a limit refused, or paid
extra usage begun), the session is stopped and resumed on Amazon Bedrock, and
new rows start on Bedrock until the subscription's reset.

`docs/lanes.tsv` (`row<TAB>lane`) says which lane prefers which row; a lane
without a row of its own takes an unlisted one, then the last one of another.

State, logs and the stop signals are in `<git dir>/lanes`. Where the file
~/.config/submilli-lanes/ssh exists (one line: the arguments of `ssh`, the
host last), every command runs on that host instead. The logs hold that host's
time; `status` and `events` show the time of the machine they are typed on.
"""

import argparse
import contextlib
import datetime
import fcntl
import json
import os
import re
import shlex
import shutil
import signal
import subprocess
import sys
import threading
import time
import zoneinfo
from pathlib import Path

REMOTE = os.environ.get("LANES_REMOTE", "github")
CLAUDE = os.environ.get("LANES_CLAUDE", "claude")
POLL = float(os.environ.get("LANES_POLL", "30"))
GRACE = float(os.environ.get("LANES_GRACE", "20"))
SSH_FILE = Path.home() / ".config/submilli-lanes/ssh"
MAIN = f"{REMOTE}/main"
# The stages that take seconds first: a failure there costs no full run.
GATE = ("scripts/check.sh --only plan,refs,interventions,contract,fmt,codegen,clippy && "
        "scripts/check.sh --conformance")
# A lane's build output (`target/`) that goes first where the disk is short: what
# the gate does not use, then what it does. Cargo makes each again.
BUILD_OUTPUT = (("quick", "debug", "doc"), ("parity", "ratchet", "release"))
MAX_RESUMES = 3
MAX_LANDING_TRIES = 4
BEDROCK = {
    "CLAUDE_CODE_USE_BEDROCK": "1",
    "CLAUDE_CODE_DISABLE_MODEL_ACCESS_FALLBACK": "1",
    "ANTHROPIC_DEFAULT_OPUS_MODEL": "global.anthropic.claude-opus-5-6",
    "ANTHROPIC_DEFAULT_SONNET_MODEL": "global.anthropic.claude-sonnet-5-5",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL": "global.anthropic.claude-haiku-5-5",
}
# How many ids a row may use before it asks for more, by the document that
# holds the ids in use.
ID_KINDS = {
    "D": (10, "docs/decisions.md", r"\bD-(\d{3,4})\b", "D-{}"),
    "I": (30, "docs/issues.md", r"\bI-(\d{3,4})\b", "I-{}"),
    "O": (8, "docs/divergences.md", r"\bO-(\d{2,4})\b", "O-{}"),
    "CD": (4, "docs/contract-divergences.md", r"\bCD-(\d{3})\b", "CD-{:03}"),
    "STC": (6, "docs/diagnostics.md", r"\bSTC(\d{4})\b", "STC{:04}"),
    "INT": (4, "docs/plan.md", r"\bINT-(\d{3})\b", "INT-{:03}"),
    "PRF": (4, "docs/plan.md", r"\bPRF-(\d{3})\b", "PRF-{:03}"),
}
# A working session that says nothing for so long is worth a look.
QUIET_MINUTES = 20
# `main` is public: what must never be in a pushed line.
SECRETS = re.compile(
    r"AKIA[0-9A-Z]{16}|ASIA[0-9A-Z]{16}|ABSK[A-Za-z0-9+/=]{20,}|lin_api_[A-Za-z0-9]{10,}|gh[pousr]_[A-Za-z0-9]{20,}"
    r"|github_pat_[A-Za-z0-9_]{20,}|sk-ant-[A-Za-z0-9-]{10,}|cio[A-Za-z0-9]{32}|-----BEGIN [A-Z ]*PRIVATE KEY")


class LaneError(Exception):
    """The lane cannot go on without the operator."""


class Interrupted(Exception):
    """`stop --now`."""


def git(*args, cwd, check=True):
    done = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True)
    if check and done.returncode:
        raise LaneError(f"git {' '.join(args)}: {done.stderr.strip()[-400:]}")
    return done


def repository():
    here = Path(__file__).resolve().parent
    common = git("rev-parse", "--path-format=absolute", "--git-common-dir", cwd=here).stdout.strip()
    return Path(common).parent


class Store:
    """The lanes' shared files."""

    def __init__(self, root):
        self.root = root
        self.dir = Path(git("rev-parse", "--path-format=absolute", "--git-common-dir", cwd=root).stdout.strip()) / "lanes"
        self.dir.mkdir(exist_ok=True)
        (self.dir / "logs").mkdir(exist_ok=True)

    def read(self, name, default):
        try:
            return json.loads((self.dir / f"{name}.json").read_text())
        except FileNotFoundError:
            return default

    def write(self, name, value):
        temporary = self.dir / f".{name}.{os.getpid()}.tmp"
        temporary.write_text(json.dumps(value, indent=1, sort_keys=True))
        temporary.replace(self.dir / f"{name}.json")

    @contextlib.contextmanager
    def lock(self, name, wait=None):
        """The named lock; `wait` runs between tries, and may raise."""
        with open(self.dir / f"{name}.lock", "w") as handle:
            while wait:
                try:
                    fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    wait()
            else:
                fcntl.flock(handle, fcntl.LOCK_EX)
            yield

    def event(self, lane, text):
        line = f"{time.strftime('%Y-%m-%d %H:%M:%S')} {lane} {text}"
        with open(self.dir / "events.log", "a") as log:
            log.write(line + "\n")
        print(line, flush=True)

    def lanes(self):
        return {p.stem[5:]: self.read(p.stem, {}) for p in sorted(self.dir.glob("lane-*.json"))}

    def signal(self, lane, now=False):
        """Whether the operator asked `lane` to stop."""
        kind = "stop-now" if now else "stop"
        return any((self.dir / f"{kind}{suffix}").exists() for suffix in ("", f"-{lane}"))


def plan_rows(text):
    """[(id, status, [dependencies])] in table order."""
    rows = []
    for line in text.splitlines():
        cells = [c.strip() for c in re.split(r"(?<!\\)\|", line)[1:-1]]
        if len(cells) == 5 and re.fullmatch(r"[A-Z]+-[0-9]+", cells[0]):
            rows.append((cells[0], cells[1], re.findall(r"[A-Z]+-[0-9]+", cells[3])))
    return rows


def choose(rows, preferences, lane, taken):
    """The row `lane` takes: its own first, then an unlisted one, then the
    last one another lane prefers (that lane starts from its first)."""
    ready = [r for r, status, _ in rows if status == "Ready" and r not in taken]
    own = [r for r in ready if preferences.get(r) == lane]
    unlisted = [r for r in ready if r not in preferences]
    others = [r for r in ready if preferences.get(r, lane) != lane]
    return (own or unlisted or others[-1:] or [None])[0]


class Lane:
    def __init__(self, store, name):
        self.store, self.name = store, name
        self.config = store.read("config", {})
        self.state = store.read(f"lane-{name}", {})
        self.tree = Path(self.config["dir"]) / name

    # --- state ---------------------------------------------------------

    def save(self, **changes):
        self.state.update(changes, updated=time.time())
        self.store.write(f"lane-{self.name}", self.state)

    def event(self, text):
        self.store.event(self.name, text)

    def sleep(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            if self.store.signal(self.name, now=True):
                raise Interrupted
            time.sleep(min(1, max(0, end - time.time())))

    # --- the row -------------------------------------------------------

    def fetch(self):
        """The published `main`: one lane at a time, tried again where the
        network or another Git process fails it."""
        for wait in (1, 5, 30, 120, None):
            with self.store.lock("fetch"):
                fetched = git("fetch", "-q", "--no-auto-maintenance", REMOTE, "main", cwd=self.store.root, check=False)
            if fetched.returncode == 0:
                return
            if wait is None:
                raise LaneError(f"git fetch: {fetched.stderr.strip()[-300:]}")
            self.sleep(min(wait, POLL * wait))

    def published(self, path):
        shown = git("show", f"{MAIN}:{path}", cwd=self.store.root, check=False)
        return shown.stdout if shown.returncode == 0 else ""

    def reserve(self):
        counters = self.store.read("ids", {})
        ranges = []
        for kind, (count, path, pattern, form) in ID_KINDS.items():
            used = max([int(n) for n in re.findall(pattern, self.published(path))] or [0])
            first = max(used, counters.get(kind, 0)) + 1
            counters[kind] = first + count - 1
            ranges.append(f"{form.format(first)} to {form.format(counters[kind])}")
        self.store.write("ids", counters)
        return ranges

    def claim(self):
        """Take a row, or None when none is Ready for this lane."""
        with self.store.lock("claim"):
            self.fetch()
            rows = plan_rows(self.published("docs/plan.md"))
            if not rows:
                raise LaneError(f"no plan rows at {MAIN}")
            parked = self.store.read("parked", {})
            taken = {s.get("row") for n, s in self.store.lanes().items() if n != self.name} | set(parked)
            back = self.store.read("unparked", {})
            for row in list(back):
                if row not in taken:
                    self.store.write("unparked", {r: b for r, b in back.items() if r != row})
                    self.save(phase="starting", row=row, session=None, started=time.time(), again=True,
                              ids=back[row]["ids"], cost=0, detail="", resume_phase=None)
                    return row
            preferences = dict(line.split("\t")[:2] for line in self.published("docs/lanes.tsv").splitlines()
                               if "\t" in line and not line.startswith("#"))
            row = choose(rows, preferences, self.name, taken)
            if row:
                self.save(phase="starting", row=row, session=None, started=time.time(), again=False,
                          ids=self.reserve(), cost=0, detail="", resume_phase=None)
            return row

    def prepare(self):
        row, branch = self.state["row"], f"row/{self.state['row']}"
        exists = git("rev-parse", "-q", "--verify", branch, cwd=self.store.root, check=False).returncode == 0
        if not self.tree.is_dir():
            git("worktree", "prune", cwd=self.store.root)
            self.tree.parent.mkdir(parents=True, exist_ok=True)
            git("worktree", "add", "-q", "--detach", str(self.tree), MAIN, cwd=self.store.root)
        if git("branch", "--show-current", cwd=self.tree).stdout.strip() == branch:
            return  # stopped right after it was made
        if self.dirty():
            raise LaneError(f"{self.tree} has uncommitted changes of no row")
        if self.state.get("again") and exists:
            git("switch", "-q", branch, cwd=self.tree)
            if git("log", "-1", "--format=%s", cwd=self.tree).stdout.strip() == f"parked {row}":
                git("reset", "-q", "--soft", "HEAD~1", cwd=self.tree)
        elif exists:
            raise LaneError(f"the branch {branch} already exists and no lane has it; inspect it, then delete it or unpark {row}")
        else:
            git("switch", "-q", "-c", branch, MAIN, cwd=self.tree)

    def dirty(self):
        return git("status", "--porcelain", "--untracked-files=all", cwd=self.tree).stdout.strip()

    # --- the agent -----------------------------------------------------

    def provider(self):
        return "subscription" if time.time() >= self.store.read("subscription", {}).get("until", 0) else "bedrock"

    def agent(self, prompt):
        """One run of the agent; (outcome, its last words). The outcome is
        `ended`, `limit` (the subscription is used up) or `error`."""
        bedrock = self.state["provider"] == "bedrock"
        env = {k: v for k, v in os.environ.items() if k not in BEDROCK}
        env["CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS"] = "0"
        model = self.config["model"]
        if bedrock:
            env.update(BEDROCK)
            env.setdefault("AWS_REGION", self.config["region"])
            model = f"global.anthropic.{model}"
        command = [CLAUDE, "-p", "--model", model, "--effort", self.config["effort"], "--permission-mode", "auto",
                   "--output-format", "stream-json", "--verbose"]
        if self.state.get("session"):
            command += ["--resume", self.state["session"]]
        log = self.store.dir / "logs" / f"{self.name}-{self.state['row']}-{time.strftime('%Y%m%d-%H%M%S')}.jsonl"
        while log.exists():
            log = log.with_name(log.stem + "x.jsonl")
        self.save(log=str(log))
        words, failed, limit, finished = "", False, False, threading.Event()
        with open(log, "w") as raw, open(f"{log}.stderr", "w") as errors:
            process = subprocess.Popen(command + [prompt], cwd=self.tree, env=env, stdin=subprocess.DEVNULL,
                                       stdout=subprocess.PIPE, stderr=errors, text=True, start_new_session=True)
            self.save(agent_pid=process.pid)

            def end():
                for number in (signal.SIGTERM, signal.SIGKILL):
                    # macOS answers EPERM for a group that is just exiting.
                    with contextlib.suppress(ProcessLookupError, PermissionError):
                        os.killpg(process.pid, number)
                    with contextlib.suppress(subprocess.TimeoutExpired):
                        process.wait(GRACE)
                        return

            def watch():
                while not finished.wait(1):
                    if self.store.signal(self.name, now=True):
                        end()
                        return

            watcher = threading.Thread(target=watch, daemon=True)
            watcher.start()
            for line in process.stdout:
                raw.write(line)
                raw.flush()
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(event, dict):
                    continue
                if event.get("type") == "system" and event.get("subtype") == "init" and event.get("session_id"):
                    self.save(session=event["session_id"])
                elif event.get("type") == "result":
                    words = str(event.get("result") or "")
                    failed = bool(event.get("is_error"))
                    self.save(cost=cost_of(self.store, self.state["row"]))
                    if failed and event.get("api_error_status") == 429 and not bedrock:
                        limit = True
                elif event.get("type") == "rate_limit_event" and not bedrock:
                    info = event.get("rate_limit_info") or {}
                    if info.get("status") == "rejected" or info.get("isUsingOverage"):
                        self.used_up(info.get("resetsAt"))
                        limit = True
                        end()
                        break
            process.stdout.close()
            try:
                code = process.wait(60)
            except subprocess.TimeoutExpired:  # it closed its output and stays
                end()
                code = 0
            finished.set()
        self.save(agent_pid=None)
        if self.store.signal(self.name, now=True):
            raise Interrupted
        if limit:
            self.used_up(None)
            return "limit", words
        if failed or code:
            return "error", words or Path(f"{log}.stderr").read_text()[-300:]
        return "ended", words

    def used_up(self, resets_at):
        """Every lane starts on Bedrock until the subscription's reset (an
        hour from now when the limit did not say)."""
        with self.store.lock("subscription"):
            until = self.store.read("subscription", {}).get("until", 0)
            if resets_at or until <= time.time():
                self.store.write("subscription", {"until": max(until, resets_at or time.time() + 3600)})

    def converse(self, prompt, wanted, fresh_prompt):
        """Run the row's session until its last line is a status in `wanted`;
        `fresh_prompt` starts a new session where the old one is lost."""
        resumes = 0
        while True:
            outcome, words = self.agent(prompt)
            last = (words.strip().splitlines() or [""])[-1].strip()
            if outcome == "ended" and last in wanted:
                return last
            fresh = not self.state.get("session")
            if outcome == "limit":
                self.save(provider="bedrock")
                self.event(f"{self.state['row']}: the subscription is used up; going on with Bedrock")
            else:
                said = " ".join(words.split())[-300:]
                if resumes == MAX_RESUMES:
                    raise LaneError(f"{self.state['row']} did not finish after {MAX_RESUMES} resumes: {said}")
                resumes += 1
                self.event(f"{self.state['row']}: session ended without a status ({outcome}: {said[-160:]!r}), resume {resumes} of {MAX_RESUMES}")
                if outcome == "error":
                    if "No conversation found" in words:
                        self.save(session=None)
                        fresh = True
                    self.sleep(min(POLL * resumes, 300))
            if fresh:
                prompt = fresh_prompt
            else:
                prompt = ("The session was interrupted (a usage limit, an error or a missing status line); background "
                          "commands and reviewers that were running are gone. Check the working tree and the work item, "
                          "start again what was lost, and go on with the same task.\n\n" + self.ending(wanted))

    @staticmethod
    def ending(wanted):
        return "The last line of your final response must be exactly one of:\n" + "\n".join(wanted)

    def statuses(self):
        return [f"PLAN-ISSUE-STATUS: done {self.state['row']}", f"PLAN-ISSUE-STATUS: blocked {self.state['row']}"]

    def task(self, again, wanted):
        row = self.state["row"]
        first = (f"Resume {row} from docs/plan.md: keep its changes, its work item docs/work-items/{row}.md and the review "
                 "base recorded there, and continue from its current state." if again
                 else f"Implement exactly {row} from docs/plan.md.")
        return f"""/implement-plan-issue

{first} Use the repository skill and AGENTS.md.

You are lane {self.name} of scripts/lanes.py: other rows are implemented at the
same time in other worktrees. So:
- Work in this worktree, on the branch row/{row}, and commit there as
  `{row}: <title>`. Never push, switch branches, rebase or touch another
  worktree: the lane's script lands the row.
- New ids come only from this row's own ranges: {'; '.join(self.state['ids'])}.
- Do not run the full gate (`scripts/check.sh` without `--only`): the script
  runs it once, after it rebases the row. Run the stages, crates and tests the
  change affects, and start the reviewers while they run.
- Keep scratch files in ~/scratch/{row.lower().replace('-', '')}.

Do not begin a second issue. Keep the required independent reviews. Continue
through implementation, repairs, reviews and commit. Missing code, review
findings, elapsed time and context compaction are remaining work, not
blockers. Stop as blocked only for a verified external prerequisite after
reasonable remedies; keep the work and record the evidence.

{self.ending(wanted)}
Use done only after {row} is Done, committed, and the working tree is clean."""

    # --- landing -------------------------------------------------------

    def rebasing(self):
        path = git("rev-parse", "--path-format=absolute", "--git-path", "rebase-merge", cwd=self.tree).stdout.strip()
        return Path(path).exists()

    def unfit(self):
        """Why the branch cannot be gated and pushed, or None."""
        row = self.state["row"]
        if self.rebasing():
            return "the rebase is not finished"
        if self.dirty():
            return "the working tree is not clean"
        if git("merge-base", "--is-ancestor", MAIN, "HEAD", cwd=self.tree, check=False).returncode:
            return f"the branch is not based on {MAIN}"
        if git("rev-list", "--count", f"{MAIN}..HEAD", cwd=self.tree).stdout.strip() == "0":
            return "the row has no commit"
        status = {r: s for r, s, _ in plan_rows((self.tree / "docs/plan.md").read_text())}
        if status.get(row) != "Done":
            return f"{row} is not Done in docs/plan.md"
        if not (self.tree / f"docs/work-items/{row}.md").is_file():
            return f"docs/work-items/{row}.md is missing"
        return None

    def promote(self):
        """Set `Ready` each `Planned` row whose dependencies are all `Done`
        now: where two lanes finish them, no session sees them all."""
        path = self.tree / "docs/plan.md"
        text = path.read_text()
        rows = plan_rows(text)
        done = {r for r, status, _ in rows if status == "Done"}
        waiting = [r for r, status, needs in rows if status == "Planned" and done.issuperset(needs)]
        for row in waiting:
            text = re.sub(rf"(?m)^(\|\s*{row}\s*\|\s*)Planned(\s*\|)", r"\1Ready\2", text, count=1)
        if waiting:
            path.write_text(text)
            git("commit", "-q", "--amend", "--no-edit", "docs/plan.md", cwd=self.tree)
            self.event(f"{self.state['row']}: made {', '.join(waiting)} Ready")

    def refuse_unsafe(self):
        """What no session may repair: these stop the lane for the operator."""
        checked = subprocess.run([sys.executable, "scripts/check-plan.py", "--approvals-unchanged", MAIN], cwd=self.tree,
                                 capture_output=True, text=True)
        approvals = [p for p in checked.stdout.splitlines() if "the operator" in p]
        if approvals:
            raise LaneError("a contract approval changed: " + "; ".join(approvals)[:400])
        added = [l for l in git("log", "-p", "--format=%B", f"{MAIN}..HEAD", cwd=self.tree).stdout.splitlines()
                 if not l.startswith("-") and SECRETS.search(l)]
        if added:
            raise LaneError(f"{len(added)} line(s) to push look like a secret; not pushed")

    def gate(self, attempt):
        log = self.store.dir / "logs" / f"{self.name}-{self.state['row']}-gate-{attempt}-{time.strftime('%H%M%S')}.log"
        self.save(phase="gate", gate_log=str(log))
        started = time.time()
        with open(log, "w") as out:
            process = subprocess.Popen(["bash", "-c", self.config["gate"]], cwd=self.tree, stdin=subprocess.DEVNULL,
                                       stdout=out, stderr=subprocess.STDOUT, start_new_session=True)
            while process.poll() is None:
                if self.store.signal(self.name, now=True):
                    with contextlib.suppress(ProcessLookupError, PermissionError):
                        os.killpg(process.pid, signal.SIGTERM)
                    process.wait()
                    raise Interrupted
                time.sleep(min(1, POLL))
        self.event(f"{self.state['row']}: gate {'passed' if process.returncode == 0 else 'FAILED'} in {(time.time() - started) / 60:.0f} min")
        return process.returncode == 0, log

    def land(self):
        row = self.state["row"]
        done = [self.statuses()[0]]
        self.save(phase="waiting to land")
        with self.store.lock("landing", wait=lambda: self.sleep(1)):
            self.event(f"{row}: landing")
            tries = 0
            while True:
                self.save(phase="landing")
                self.fetch()
                based = git("merge-base", "--is-ancestor", MAIN, "HEAD", cwd=self.tree, check=False).returncode == 0
                if not self.rebasing() and not self.dirty() and not based:
                    git("rebase", MAIN, cwd=self.tree, check=False)
                problem = self.unfit()
                if problem is None:
                    self.promote()
                    self.refuse_unsafe()
                    passed, log = self.gate(tries + 1)
                    if passed and not self.dirty():
                        self.refuse_unsafe()
                        for wait in (5, 30, 120, None):
                            pushed = git("push", "-q", REMOTE, "HEAD:refs/heads/main", cwd=self.tree, check=False)
                            if pushed.returncode == 0 or "rejected" in pushed.stderr:
                                break
                            if wait is None:
                                raise LaneError(f"push failed: {pushed.stderr.strip()[-300:]}")
                            self.sleep(min(wait, POLL * wait))
                        if pushed.returncode == 0:
                            break
                        self.event(f"{row}: main moved meanwhile; rebasing again")
                        continue
                    problem = f"the full gate failed; its output is in {log}" if not passed else "the gate left changes in the working tree"
                tries += 1
                if tries > MAX_LANDING_TRIES:
                    raise LaneError(f"{row} could not land after {MAX_LANDING_TRIES} repairs: {problem}")
                self.event(f"{row}: repair {tries}: {problem}")
                self.save(phase="repair")
                self.converse(self.repair(problem, done), done, self.repair(problem, done))
            commit = git("rev-parse", "--short", "HEAD", cwd=self.tree).stdout.strip()
        git("switch", "-q", "--detach", cwd=self.tree)
        git("branch", "-q", "-D", f"row/{row}", cwd=self.tree)
        minutes = (time.time() - self.state["started"]) / 60
        with open(self.store.dir / "summary.tsv", "a") as summary:
            summary.write(f"{time.strftime('%Y-%m-%d %H:%M')}\t{self.name}\t{row}\t{minutes:.0f}\t{self.state.get('cost', 0)}\t{self.state['provider']}\t{commit}\n")
        self.event(f"{row}: LANDED as {commit} after {minutes / 60:.1f} h, ${self.state.get('cost', 0)}")
        lower = row.lower().replace("-", "")
        for scratch in [Path.home() / "scratch" / lower, *Path.home().glob(f"scratch-{lower}*")]:
            if scratch.is_dir() and not scratch.is_symlink():
                shutil.rmtree(scratch, ignore_errors=True)

    def repair(self, problem, wanted):
        row = self.state["row"]
        return f"""The lane's script is landing {row} on {MAIN} (already fetched), and stopped: {problem}.

Other rows landed since this one's base. Finish the landing's rebase and
repair what is wrong, on the branch row/{row}:
- If a rebase is in progress, resolve its conflicts and continue it. Both
  rows' work stays. Count and generated files (`counts.tsv`, `explained.tsv`,
  ledgers, `.divergences`) are never merged by hand: take `main`'s and write
  them again with their update command.
- Commit a repair as part of the row (amend its commit); do not push.
- Run the stages and tests the repair affects, not the full gate: the script
  runs it again.
- A conflict in code that needed more than keeping both sides, or a repair
  that changes behavior, gets the light fix check of the row's reviewers
  (AGENTS.md, Review policy) before you finish.

{self.ending(wanted)}
Use it only when the branch is based on {MAIN} and the working tree is clean."""

    # --- the loop ------------------------------------------------------

    def park(self):
        row = self.state["row"]
        if self.dirty():
            git("add", "-A", cwd=self.tree)
            git("commit", "-q", "--no-verify", "-m", f"parked {row}", cwd=self.tree)
        git("switch", "-q", "--detach", MAIN, cwd=self.tree)
        with self.store.lock("claim"):
            parked = self.store.read("parked", {})
            parked[row] = {"lane": self.name, "at": time.time(), "ids": self.state["ids"], "log": self.state.get("log")}
            self.store.write("parked", parked)
            self.save(row=None, session=None)
        self.event(f"{row}: PARKED, it reports itself blocked; the work is on row/{row}")

    def enough_disk(self):
        """Room for a row, or `LaneError`. Asked between two rows, when no session and no gate of this lane runs."""
        target = self.tree / "target"
        for output in (*BUILD_OUTPUT, ()):
            free = shutil.disk_usage(self.store.root).free // 2**30
            if free >= self.config["min_free_gb"]:
                return
            found = [name for name in output if not target.is_symlink() and (target / name).is_dir()]
            for name in found:
                shutil.rmtree(target / name, ignore_errors=True)
            if found:
                self.event(f"only {free} GB free on the disk: cleared {', '.join(found)} of its own target/")
        raise LaneError(f"only {free} GB free on the disk")

    def one_row(self):
        """False when the lane has nothing to do."""
        row = self.state.get("row")
        if row and self.state.get("resume_phase"):
            self.save(provider=self.provider())
            self.event(f"{row}: resuming ({self.state['resume_phase']}) on the {self.state['provider']}")
            prompt = self.task(True, self.statuses())
        else:
            if not row:
                self.enough_disk()
                row = self.claim()
                if not row:
                    return False
            self.prepare()
            self.save(provider=self.provider(), resume_phase="working")
            self.event(f"{row}: started on the {self.state['provider']}")
            prompt = self.task(self.state["again"], self.statuses())
        if self.state.get("resume_phase") != "landing":
            self.save(phase="working")
            if self.converse(prompt, self.statuses(), self.task(True, self.statuses())) == self.statuses()[1]:
                self.park()
                return True
            self.save(resume_phase="landing")
        self.land()
        self.save(row=None, session=None, resume_phase=None)
        return True

    def run(self):
        with open(self.store.dir / f"run-{self.name}.lock", "w") as own:
            try:
                fcntl.flock(own, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                raise SystemExit(f"lane {self.name} already runs")
            self.save(pid=os.getpid())
            try:
                idle = False
                while True:
                    # An unfinished row goes on; the signal keeps new rows from starting.
                    if self.store.signal(self.name) and not self.state.get("row"):
                        self.save(phase="stopped", detail="the stop signal")
                        self.event("stopped: the stop signal, its row landed")
                        return 0
                    if self.one_row():
                        idle = False
                        continue
                    busy = [n for n, s in self.store.lanes().items() if n != self.name and s.get("row") and s.get("phase") not in ("failed", "stopped")]
                    if not busy:
                        self.save(phase="stopped", detail="no Ready row")
                        self.event("stopped: no Ready row and no lane at work")
                        return 0
                    if not idle:
                        self.event("waiting: no Ready row for it")
                    idle = True
                    self.save(phase="waiting", detail="no Ready row")
                    self.sleep(POLL)
            except Interrupted:
                self.save(phase="stopped", detail="interrupted")
                self.event("stopped at once; `start` resumes its row")
                return 0
            except Exception as error:  # the operator reads it in `status`
                self.save(phase="failed", detail=str(error)[:600])
                self.event(f"FAILED: {error}")
                return 3


# --- the operator's commands ------------------------------------------------


def alive(state):
    pid = state.get("pid")
    if not pid:
        return False
    with contextlib.suppress(OSError):
        os.kill(pid, 0)
        return True
    return False


def names(count):
    return [chr(ord("A") + i) for i in range(count)]


def command_start(store, args):
    config = store.read("config", {})
    cores = os.cpu_count() or 1
    for key, default in (("lanes", 3), ("model", "claude-opus-5-6"), ("effort", "high"), ("region", "us-west-2"),
                         ("gate", GATE), ("dir", str(Path.home() / "lanes")),
                         ("min_free_gb", 60), ("memory_gb", 56)):
        given = getattr(args, key, None)
        config[key] = given if given is not None else config.get(key, default)
    if not 1 <= config["lanes"] <= 8:
        raise SystemExit("--lanes must be 1..8")
    store.write("config", config)
    wanted = args.lane or names(config["lanes"])
    if not args.lane:
        (store.dir / "stop").unlink(missing_ok=True)
    (store.dir / "stop-now").unlink(missing_ok=True)
    share = max(1, cores // config["lanes"])
    for index, lane in enumerate(names(8)):
        if lane not in wanted:
            continue
        for kind in ("stop", "stop-now"):
            (store.dir / f"{kind}-{lane}").unlink(missing_ok=True)
        state = store.read(f"lane-{lane}", {})
        if alive(state) and state.get("phase") not in ("stopped", "failed"):
            print(f"{lane}: already runs")
            continue
        store.write(f"lane-{lane}", {**state, "phase": "launching", "pid": None, "updated": time.time()})
        command = [sys.executable, str(Path(__file__).resolve()), "--local", "run", lane]
        if shutil.which("systemd-run") and not args.plain:
            first = (index * share) % cores
            subprocess.run(["systemctl", "--user", "reset-failed", f"lane-{lane}"], capture_output=True)
            command = ["systemd-run", "--user", "--quiet", f"--unit=lane-{lane}", "--collect",
                       f"--property=CPUAffinity={first}-{first + share - 1}", f"--property=MemoryMax={config['memory_gb']}G",
                       "--property=KillMode=control-group", "--property=LimitNOFILE=65536", f"--setenv=PATH={os.environ['PATH']}",
                       f"--working-directory={store.root}", *command]
            subprocess.run(command, check=True)
        else:
            out = open(store.dir / f"lane-{lane}.out", "a")
            subprocess.Popen(command, cwd=store.root, stdin=subprocess.DEVNULL, stdout=out, stderr=out, start_new_session=True)
        store.event(lane, "started")
    return 0


def command_stop(store, args):
    kind = "stop-now" if args.now else "stop"
    for suffix in [f"-{lane}" for lane in args.lane] or [""]:
        (store.dir / f"{kind}{suffix}").touch()
    store.event("-", f"operator: {kind} {' '.join(args.lane) or 'every lane'}")
    if not args.now:
        print("Each lane finishes and lands its row, then stops. `start` begins again; `stop --now` interrupts.")
    return 0


def last_action(log):
    """The newest thing a session did, from the end of its events."""
    try:
        with open(log, "rb") as raw:
            raw.seek(max(0, os.fstat(raw.fileno()).st_size - 200_000))
            lines = raw.read().decode(errors="replace").splitlines()
        age = (time.time() - os.path.getmtime(log)) / 60
    except (OSError, TypeError):
        return None, ""
    for line in reversed(lines):
        shown = readable(line)
        if shown:
            return age, shown
    return age, ""


def readable(line):
    try:
        event = json.loads(line)
        content = (event.get("message") or {}).get("content") if event.get("type") == "assistant" else None
    except (ValueError, AttributeError):
        return ""
    if event.get("type") == "result":
        return f"session ended: {event.get('subtype')}"
    for part in reversed(content or []):
        if part.get("type") == "text":
            return "says: " + " ".join(part["text"].split())[:150]
        if part.get("type") == "tool_use":
            given = part["input"]
            return f"{part['name']}: " + " ".join(str(given.get("description") or given.get("command") or given.get("file_path") or "").split())[:150]
    return ""


def cost_of(store, row):
    """What a row's sessions cost, from their logs. A run reports its session's
    total so far at the end of each turn, a resumed run with what the runs
    before it cost: the greatest total of each session counts, once."""
    totals = {}
    for log in (store.dir / "logs").glob(f"*-{row}-*.jsonl"):
        session = log.name
        with open(log, errors="replace") as lines:
            for line in lines:
                if '"total_cost_usd"' not in line and '"init"' not in line:
                    continue
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(event, dict) or event.get("type") not in ("system", "result"):
                    continue
                session = event.get("session_id") or session
                if event["type"] == "result":
                    totals[session] = max(totals.get(session, 0), event.get("total_cost_usd") or 0)
    return round(sum(totals.values()), 2)


def with_cost(store, line):
    """A line of the summary with its row's cost by the logs, where they are kept."""
    cells = line.split("\t")
    cells[4] = str(cost_of(store, cells[2]) or cells[4])
    return "\t".join(cells)


def review_of(store, row):
    """Where a row's review is, from the events of its sessions; None before
    the first reviewer starts. The full round is the reviewers' first run, a
    fix check each later run of one that has reported (D-1023)."""
    reviewers, full, since = {}, 0, None
    logs = (store.dir / "logs").glob(f"*-{row}-*.jsonl")
    for log in sorted(logs, key=lambda path: path.name.split(f"-{row}-")[1]):
        for reviewer in reviewers.values():  # a session that ended took its reviewers with it
            reviewer["running"] = False
        with open(log, errors="replace") as lines:
            for line in lines:
                if not any(word in line for word in ('"local_agent"', '"background_tasks_changed"', '"task_notification"')):
                    continue
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                kind, task, at = event.get("subtype"), event.get("task_id"), event.get("written_at")
                if event.get("type") != "system":
                    continue
                if kind == "background_tasks_changed":
                    running = {t.get("task_id") for t in event.get("tasks", [])}
                    ended = [r for i, r in reviewers.items() if r["running"] and i not in running]
                elif kind == "task_notification":
                    ended = [r for i, r in reviewers.items() if r["running"] and i == task]
                else:
                    ended = []
                for reviewer in ended:
                    reviewer["running"], since = False, at
                if kind != "task_started" or event.get("task_type") != "local_agent":
                    continue
                said = (event.get("description") or "").lower()
                if task in reviewers:
                    if not reviewers[task]["running"]:
                        reviewers[task].update(running=True, checks=reviewers[task]["checks"] + 1)
                        since = at
                elif "fix check" in said:
                    checks = max([r["checks"] for r in reviewers.values() if not r["running"]] or [0]) + 1
                    reviewers[task] = {"running": True, "checks": checks}
                    since = at
                elif "review" in said:
                    if not any(r["running"] for r in reviewers.values()):
                        reviewers, full = {}, full + 1
                    reviewers[task] = {"running": True, "checks": 0}
                    since = at
    if not reviewers:
        return None
    checks = max(r["checks"] for r in reviewers.values())
    asked = [r for r in reviewers.values() if r["checks"] == checks]
    minutes = None
    if since:
        with contextlib.suppress(ValueError):
            minutes = round((time.time() - datetime.datetime.fromisoformat(since.replace("Z", "+00:00")).timestamp()) / 60)
    return {"round": full + checks, "full_rounds": full, "fix_checks": checks, "reviewers": len(asked),
            "reading": sum(r["running"] for r in asked), "minutes": minutes}


def review_text(review):
    kind = f"fix check {review['fix_checks']}" if review["fix_checks"] else "full"
    now = f"{review['reading']} of {review['reviewers']} reviewing" if review["reading"] else "fixing"
    return f"round {review['round']}, {kind}: {now}" + (f" {review['minutes']}m" if review["minutes"] is not None else "")


def table(head, rows):
    widths = [max(len(str(row[i])) for row in [head, *rows]) for i in range(len(head))]
    return "\n".join("  ".join(str(cell).ljust(width) for cell, width in zip(row, widths)).rstrip() for row in [head, *rows])


def zone_here():
    """The name of this machine's time zone, `America/Los_Angeles`, if it says one."""
    name = os.environ.get("TZ") or os.path.realpath("/etc/localtime").partition("zoneinfo/")[2]
    return name if re.fullmatch(r"[A-Za-z0-9_+/-]+", name) else None


def viewer_time(at):
    """A moment in the time zone of who asks: `LANES_TZ`, which the machine they
    type on sends, or this machine's."""
    with contextlib.suppress(ValueError, OSError, zoneinfo.ZoneInfoNotFoundError):
        return at.astimezone(zoneinfo.ZoneInfo(os.environ["LANES_TZ"]) if os.environ.get("LANES_TZ") else None)
    return at.astimezone()


def logged_time(text):
    """A line of a log with the time it begins with, this machine's, as the viewer's."""
    stamp = re.match(r"\d{4}-\d\d-\d\d \d\d:\d\d(:\d\d)?", text)
    if not stamp:
        return text
    form = "%Y-%m-%d %H:%M" + (":%S" if stamp[1] else "")
    try:
        return viewer_time(datetime.datetime.strptime(stamp[0], form)).strftime(form) + text[stamp.end():]
    except ValueError:
        return text


def spent_time(minutes):
    return f"{int(minutes) // 60}h {int(minutes) % 60:02}m"


def snapshot(store):
    lanes = {}
    for name, state in store.lanes().items():
        age, action = last_action(state.get("log"))
        phase = state.get("phase", "?")
        launching = phase == "launching" and time.time() - state.get("updated", 0) < 60
        if phase not in ("stopped", "failed") and not launching and not alive(state):
            phase = "DEAD"
        lanes[name] = {"phase": phase, "row": state.get("row"), "provider": state.get("provider"),
                       "minutes": round((time.time() - state["started"]) / 60) if state.get("row") else None,
                       "cost": (cost_of(store, state["row"]) if state.get("row") else 0) or state.get("cost"), "detail": state.get("detail", ""), "idle_minutes": round(age) if age is not None else None,
                       "last": action, "stopping": store.signal(name),
                       "review": review_of(store, state["row"]) if state.get("row") else None}
    summary = store.dir / "summary.tsv"
    until = store.read("subscription", {}).get("until", 0)
    return {"lanes": lanes, "parked": store.read("parked", {}), "landed": [with_cost(store, line) for line in summary.read_text().splitlines()[-10:]] if summary.exists() else [],
            "bedrock_until": until if until > time.time() else None, "free_gb": shutil.disk_usage(store.root).free // 2**30,
            "load": round(os.getloadavg()[0], 1)}


def command_status(store, args):
    seen = snapshot(store)
    if args.json:
        print(json.dumps(seen, indent=1))
        return 0
    rows, notes = [], []
    for name, lane in seen["lanes"].items():
        working = lane["phase"] == "working"
        phase = ("review" if lane["review"] else "in progress") if working else lane["phase"]
        # The cost of a session is known when it ends.
        rows.append((name, lane["row"] or "-", phase, review_text(lane["review"]) if working and lane["review"] else "-",
                     spent_time(lane["minutes"]) if lane["row"] else "-", f"${lane['cost']:.2f}" if lane["row"] and lane["cost"] else "-",
                     lane["provider"] if lane["row"] and lane["provider"] else "-"))
        if lane["stopping"] and lane["row"]:
            notes.append(f"{name}: stops after this row")
        if lane["phase"] in ("failed", "stopped", "waiting"):
            if lane["detail"]:
                notes.append(f"{name}: {lane['detail']}")
        elif lane["row"] and args.verbose and lane["last"]:
            notes.append(f"{name}: {lane['idle_minutes']} min ago  {lane['last']}")
        elif working and (lane["idle_minutes"] or 0) >= QUIET_MINUTES:
            notes.append(f"{name}: nothing new in its session for {lane['idle_minutes']} min")
    print(table(("LANE", "ROW", "STATUS", "REVIEW", "RUNNING", "COST", "PROVIDER"), rows))
    if notes:
        print("\n" + "\n".join(notes))
    for row, parked in seen["parked"].items():
        print(f"parked: {row} (lane {parked['lane']}); `unpark {row}` once its blocker is gone")
    if seen["bedrock_until"]:
        print(f"new rows start on Bedrock until {viewer_time(datetime.datetime.fromtimestamp(seen['bedrock_until'])):%Y-%m-%d %H:%M}")
    if seen["landed"]:
        landed = [line.split("\t") for line in seen["landed"]]
        print("\n" + table((f"LANDED ({viewer_time(datetime.datetime.now()):%Z})", "LANE", "ROW", "TOOK", "COST", "PROVIDER", "COMMIT"),
                           [(logged_time(at), lane, row, spent_time(float(minutes)), f"${float(cost):.2f}", on, commit) for at, lane, row, minutes, cost, on, commit in landed]))
    print(f"\ndisk {seen['free_gb']} GB free, load {seen['load']}")
    return 0


def command_events(store, args):
    path = store.dir / "events.log"
    path.touch()
    tail = subprocess.Popen(["tail", "-n", str(args.n), *(["-F"] if args.f else []), str(path)], stdout=subprocess.PIPE, text=True)
    for line in tail.stdout:
        print(logged_time(line), end="", flush=True)
    return tail.wait()


def command_log(store, args):
    log = store.read(f"lane-{args.lane}", {}).get("log")
    if not log:
        raise SystemExit(f"lane {args.lane} has no session yet")
    tail = subprocess.Popen(["tail", "-n", "+1", *(["-F"] if args.f else []), log], stdout=subprocess.PIPE, text=True)
    for line in tail.stdout:
        shown = readable(line)
        if shown:
            print(shown, flush=True)
    return 0


def command_unpark(store, args):
    with store.lock("claim"):
        parked = store.read("parked", {})
        if args.row not in parked:
            raise SystemExit(f"{args.row} is not parked")
        back = store.read("unparked", {})
        back[args.row] = parked.pop(args.row)
        store.write("unparked", back)
        store.write("parked", parked)
    store.event("-", f"operator: unpark {args.row}")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--local", action="store_true", help="run here even where an ssh host is configured")
    commands = parser.add_subparsers(dest="command", required=True)
    start = commands.add_parser("start")
    start.add_argument("lane", nargs="*", help="only these lanes (A, B, ...)")
    start.add_argument("--lanes", type=int)
    start.add_argument("--model")
    start.add_argument("-e", "--effort")
    start.add_argument("--region")
    start.add_argument("--gate")
    start.add_argument("--dir")
    start.add_argument("--min-free-gb", type=int)
    start.add_argument("--memory-gb", type=int)
    start.add_argument("--plain", action="store_true", help="without systemd's core and memory limits")
    stop = commands.add_parser("stop")
    stop.add_argument("--now", action="store_true")
    stop.add_argument("lane", nargs="*")
    status = commands.add_parser("status")
    status.add_argument("--json", action="store_true")
    status.add_argument("-v", "--verbose", action="store_true")
    events = commands.add_parser("events")
    events.add_argument("-f", action="store_true")
    events.add_argument("-n", type=int, default=30)
    log = commands.add_parser("log")
    log.add_argument("lane")
    log.add_argument("-f", action="store_true")
    commands.add_parser("unpark").add_argument("row")
    commands.add_parser("run").add_argument("lane")
    args = parser.parse_args()
    for lane in args.lane if isinstance(getattr(args, "lane", None), list) else [getattr(args, "lane", None) or "A"]:
        if not re.fullmatch("[A-H]", lane):
            parser.error(f"a lane is a letter A to H, not {lane}")
    if not args.local and SSH_FILE.exists():
        remote = " ".join(shlex.quote(a) for a in ["python3", "scripts/lanes.py", "--local", *sys.argv[1:]])
        host = shlex.split(SSH_FILE.read_text())
        os.execvp("ssh", ["ssh", *host, f"cd ~/git/ts-rust && export PATH=$HOME/.local/bin:$HOME/.cargo/bin:$PATH XDG_RUNTIME_DIR=/run/user/$(id -u) LANES_TZ={zone_here() or ''} && {remote}"])
    store = Store(repository())
    if args.command == "run":
        return Lane(store, args.lane).run()
    return globals()[f"command_{args.command}"](store, args)


if __name__ == "__main__":
    sys.exit(main())
