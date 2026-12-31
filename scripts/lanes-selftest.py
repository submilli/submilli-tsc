#!/usr/bin/env python3
"""Tests of scripts/lanes.py: the lanes run against a temporary repository
with a fake agent and a fake gate. No network, no build.

    scripts/lanes-selftest.py [test name ...]
"""

import concurrent.futures
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import traceback
import types
from pathlib import Path

HERE = Path(__file__).resolve().parent

# The agent: `behavior/<ROW>` holds one word per run, taken in turn (the last
# one repeats); every prompt and setting is appended to `calls`.
AGENT = r'''#!/usr/bin/env python3
import json, os, re, subprocess, sys, time, uuid
from pathlib import Path
base = Path(os.environ["FAKE"]); args = sys.argv[1:]; prompt = args[-1]
branch = subprocess.run(["git", "branch", "--show-current"], capture_output=True, text=True).stdout.strip()
row = re.search(r"PLAN-ISSUE-STATUS: done (\S+)", prompt)[1]
bedrock = os.environ.get("CLAUDE_CODE_USE_BEDROCK") == "1"
resume = args[args.index("--resume") + 1] if "--resume" in args else None
with open(base / "calls", "a") as f:
    f.write(json.dumps({"row": row, "bedrock": bedrock, "resume": resume, "branch": branch, "model": args[args.index("--model") + 1], "prompt": prompt, "at": time.time()}) + "\n")
b = base / "behavior" / row
words = b.read_text().split() if b.exists() else ["done"]
if len(words) > 1: b.write_text(" ".join(words[1:]))
word = words[0]
say = lambda e: print(json.dumps(e), flush=True)
say({"type": "system", "subtype": "init", "session_id": resume or str(uuid.uuid4())})
def git(*a): subprocess.run(["git", *a], check=True, capture_output=True)
def finish(text, **more): say({"type": "result", "subtype": "success", "is_error": False, "result": text, "total_cost_usd": 1.5, **more}); sys.exit(0)
def implement():
    plan = Path("docs/plan.md"); t = plan.read_text()
    t = re.sub(rf"\| {row} \| [^|]+ \|", f"| {row} | Done |", t)
    done = set(re.findall(r"\| (\S+) \| Done \|", t))
    out = []
    for l in t.splitlines():
        c = [x.strip() for x in l.split("|")[1:-1]]
        if len(c) == 5 and c[1] == "Planned" and all(d in done for d in re.findall(r"[A-Z]+-\d+", c[3])): l = l.replace("| Planned |", "| Ready |")
        out.append(l)
    plan.write_text("\n".join(out) + "\n")
    Path(f"docs/work-items/{row}.md").write_text("x\n")
    if Path("shared").exists(): Path("shared").write_text(f"{row}\n")
    git("add", "-A"); git("commit", "-q", "-m", f"{row}: work")
if word == "limit":
    say({"type": "rate_limit_event", "rate_limit_info": {"status": "rejected", "resetsAt": time.time() + 3600}}); time.sleep(60)
if word == "overage":
    say({"type": "rate_limit_event", "rate_limit_info": {"status": "rejected", "isUsingOverage": True, "resetsAt": time.time() + 3600}}); time.sleep(60)
if word == "429": finish("You've hit your limit", is_error=True, api_error_status=429)
if word == "crash": sys.exit(1)
if word == "lost": finish("No conversation found with session ID", is_error=True)
if word == "silent": finish("I am still working")
if word == "slow": time.sleep(60)
if word == "wait":
    while not (base / "go").exists(): time.sleep(0.05)
if word == "blocked":
    Path("wip").write_text("half\n"); finish(f"No access.\nPLAN-ISSUE-STATUS: blocked {row}")
if word == "secret": Path("leak").write_text("lin_" + "api_" + "a" * 30 + "\n")
if word == "badgate": Path("broken").write_text("x\n")
if word == "approve": Path("docs/approved").write_text("x\n")
rebasing = Path(subprocess.run(["git", "rev-parse", "--git-path", "rebase-merge"], capture_output=True, text=True).stdout.strip()).exists()
if rebasing:
    Path("shared").write_text("both\n")
    for f in ("docs/plan.md",):
        t = Path(f).read_text()
        if "<<<<" in t:
            both = set(re.findall(r"\| (\S+) \| Done \|", t)); keep = []; ours = True
            for l in t.splitlines():
                if l.startswith("<<<<"): ours = True; continue
                if l.startswith("===="): ours = False; continue
                if l.startswith(">>>>"): ours = True; continue
                if ours: keep.append(l)
            Path(f).write_text("\n".join(re.sub(rf"\| ({'|'.join(both)}) \| [^|]+ \|", r"| \1 | Done |", l) for l in keep) + "\n")
    git("add", "-A"); git("-c", "core.editor=true", "rebase", "--continue"); finish(f"PLAN-ISSUE-STATUS: done {row}")
if "The lane's script is landing" in prompt:
    Path("broken").unlink(missing_ok=True); git("add", "-A"); git("commit", "-q", "--amend", "--no-edit"); finish(f"PLAN-ISSUE-STATUS: done {row}")
implement()
say({"type": "result", "subtype": "success", "is_error": False, "result": "A turn ended.", "total_cost_usd": 1.0})
finish(f"All done.\nPLAN-ISSUE-STATUS: done {row}")
'''

GATE = r'''#!/usr/bin/env python3
import os, sys, time
from pathlib import Path
base = Path(os.environ["FAKE"])
running = base / "gate-running"
try: running.mkdir()
except FileExistsError: (base / "two-gates").touch()
time.sleep(0.15)
running.rmdir()
with open(base / "gates", "a") as f: f.write(Path.cwd().name + "\n")
sys.exit(1 if Path("broken").exists() else 0)
'''

CHECK_PLAN = '''import sys
from pathlib import Path
if Path("docs/approved").exists(): print("CD-001 became Approved; only the operator approves or rejects"); sys.exit(1)
'''


class World:
    def __init__(self, directory, rows, lanes=2, preferences="", shared=False):
        self.base = Path(directory).resolve()
        self.env = {**os.environ, "FAKE": str(self.base), "LANES_CLAUDE": str(self.base / "claude"), "LANES_REMOTE": "github",
                    "LANES_POLL": "0.2", "LANES_GRACE": "1", "HOME": str(self.base / "home"),
                    "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}
        self.lanes = lanes
        (self.base / "behavior").mkdir()
        (self.base / "home").mkdir()
        for name, text in (("claude", AGENT), ("gate", GATE)):
            (self.base / name).write_text(text)
            (self.base / name).chmod(0o755)
        self.git("init", "-q", "--bare", "-b", "main", "remote.git", cwd=self.base)
        self.root = self.base / "repo"
        self.git("clone", "-q", "-o", "github", str(self.base / "remote.git"), str(self.root), cwd=self.base)
        (self.root / "docs/work-items").mkdir(parents=True)
        (self.root / "scripts").mkdir()
        (self.root / "docs/work-items/README.md").write_text("x\n")
        plan = "| ID | Status | T | D | A |\n|---|---|---|---|---|\n" + "".join(f"| {i} | {s} | t | {d or '—'} | a |\n\n" for i, s, d in rows)
        (self.root / "docs/plan.md").write_text(plan)
        (self.root / "docs/decisions.md").write_text("| D-1021 | x |\n")
        (self.root / "docs/lanes.tsv").write_text(preferences)
        if shared:
            (self.root / "shared").write_text("base\n")
        (self.root / "scripts/lanes.py").write_text((HERE / "lanes.py").read_text())
        (self.root / "scripts/check-plan.py").write_text(CHECK_PLAN)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "base")
        self.git("push", "-q", "github", "HEAD:main")
        self.state = self.root / ".git/lanes"

    def git(self, *args, cwd=None):
        return subprocess.run(["git", *args], cwd=cwd or self.root, env=self.env, check=True, capture_output=True, text=True).stdout

    def behave(self, row, *words):
        (self.base / "behavior" / row).write_text(" ".join(words))

    def lane(self, *args):
        done = subprocess.run([sys.executable, "scripts/lanes.py", "--local", *args], cwd=self.root, env=self.env, capture_output=True, text=True, timeout=30)
        assert done.returncode == 0, done.stderr + done.stdout
        return done.stdout

    def start(self, *args):
        self.lane("start", "--plain", "--lanes", str(self.lanes), "--gate", str(self.base / "gate"), "--dir", str(self.base / "lanes"),
                  "--min-free-gb", "0", *args)

    def status(self):
        return json.loads(self.lane("status", "--json"))

    def until(self, what, seconds=25):
        end = time.time() + seconds
        while time.time() < end:
            if what():
                return
            time.sleep(0.1)
        raise AssertionError("timed out\n" + self.events())

    def finished(self):
        states = [json.loads(p.read_text()) for p in self.state.glob("lane-*.json")]
        return len(states) >= self.lanes and all(s.get("phase") in ("stopped", "failed") for s in states)

    def events(self):
        return (self.state / "events.log").read_text()

    def calls(self, row=None):
        path = self.base / "calls"
        calls = [json.loads(l) for l in path.read_text().splitlines()] if path.exists() else []
        return [c for c in calls if row in (None, c["row"])]

    def landed(self):
        return [l.split(":")[0] for l in self.git("--git-dir", str(self.base / "remote.git"), "log", "--reverse", "--format=%s", "main").splitlines()[1:]]


def ready(*names):
    return [(n, "Ready", "") for n in names]


def test_rows_land_in_parallel(w):
    """Two lanes work at once, one gate per row, never two gates at a time."""
    w.start()
    w.until(w.finished)
    assert sorted(w.landed()) == ["INT-001", "INT-002", "PRF-001", "PRF-002", "PRF-003"], w.events()
    assert not (w.base / "two-gates").exists()
    assert len((w.base / "gates").read_text().splitlines()) == 5
    assert {c["branch"] for c in w.calls("PRF-001")} == {"row/PRF-001"}
    firsts = [c["row"] for c in w.calls()][:2]
    assert sorted(firsts) == ["INT-001", "PRF-001"], firsts
    ids = [c["prompt"].split("own ranges: ")[1].split(";")[0] for c in w.calls()]
    assert len(set(ids)) == 5 and "D-1022 to D-1031" in ids, ids
    assert not w.git("branch", "--list", "row/*").strip()
    assert all(line.split("\t")[4] == "1.5" for line in (w.state / "summary.tsv").read_text().splitlines())


test_rows_land_in_parallel.world = dict(rows=ready("PRF-001", "PRF-002") + [("PRF-003", "Planned", "PRF-002, INT-001")] + ready("INT-001", "INT-002"),
                                        preferences="INT-001\tB\nINT-002\tB\nPRF-001\tA\nPRF-002\tA\n")


def test_stop_lets_each_lane_land_its_row(w):
    w.behave("PRF-001", "wait")
    w.behave("PRF-002", "wait")
    w.start()
    w.until(lambda: len(w.calls()) == 2)
    w.lane("stop")
    assert all(l["stopping"] for l in w.status()["lanes"].values())
    (w.base / "go").touch()
    w.until(w.finished)
    assert sorted(w.landed()) == ["PRF-001", "PRF-002"], w.events()
    w.start()
    w.until(w.finished)
    assert sorted(w.landed()) == ["PRF-001", "PRF-002", "PRF-003"], w.events()


test_stop_lets_each_lane_land_its_row.world = dict(rows=ready("PRF-001", "PRF-002", "PRF-003"))


def test_stop_of_one_lane(w):
    w.behave("PRF-001", "wait")
    w.behave("INT-001", "wait")
    w.start()
    w.until(lambda: len(w.calls()) == 2)
    w.lane("stop", "A")
    (w.base / "go").touch()
    w.until(w.finished)
    assert len(w.landed()) == 3 and {c["row"] for c in w.calls()} == {"PRF-001", "INT-001", "PRF-002"}
    assert "A stopped: the stop signal" in w.events() and "B stopped: no Ready row" in w.events(), w.events()


test_stop_of_one_lane.world = dict(rows=ready("PRF-001", "INT-001", "PRF-002"), preferences="PRF-001\tA\nINT-001\tB\n")


def test_stop_now_interrupts_and_start_resumes(w):
    w.behave("PRF-001", "slow", "done")
    w.start()
    w.until(lambda: w.calls() and w.status()["lanes"]["A"]["phase"] == "working")
    w.until(lambda: json.loads((w.state / "lane-A.json").read_text()).get("session"))
    began = time.time()
    w.lane("stop", "--now")
    w.until(w.finished)
    assert time.time() - began < 10 and w.landed() == []
    w.start()
    w.until(w.finished)
    first, second = w.calls("PRF-001")
    assert second["resume"] and w.landed() == ["PRF-001"], w.events()


test_stop_now_interrupts_and_start_resumes.world = dict(rows=ready("PRF-001"), lanes=1)


def test_used_up_subscription_goes_on_with_bedrock(w):
    w.behave("PRF-001", "limit", "done")
    w.start()
    w.until(w.finished)
    first, second = w.calls("PRF-001")
    assert not first["bedrock"] and second["bedrock"] and second["resume"]
    assert second["model"] == "global.anthropic.claude-opus-5-6"
    assert w.calls("PRF-002")[0]["bedrock"] and w.status()["bedrock_until"]
    (w.state / "subscription.json").write_text(json.dumps({"until": time.time() - 1}))
    assert w.landed() == ["PRF-001", "PRF-002"]


test_used_up_subscription_goes_on_with_bedrock.world = dict(rows=ready("PRF-001", "PRF-002"), lanes=1)


def test_paid_extra_usage_and_refused_requests_switch_too(w):
    w.behave("PRF-001", "overage", "done")
    w.start()
    w.until(w.finished)
    (w.state / "subscription.json").write_text(json.dumps({"until": 0}))
    assert [c["bedrock"] for c in w.calls("PRF-001")] == [False, True]
    w.git("fetch", "-q", "github")
    w.git("reset", "-q", "--hard", "github/main")
    (w.root / "docs/plan.md").write_text((w.root / "docs/plan.md").read_text() + "| PRF-009 | Ready | t | — | a |\n")
    w.git("commit", "-qam", "OP-1: row")
    w.git("push", "-q", "github", "HEAD:main")
    w.behave("PRF-009", "429", "done")
    w.start()
    w.until(w.finished)
    assert [c["bedrock"] for c in w.calls("PRF-009")] == [False, True], w.events()


test_paid_extra_usage_and_refused_requests_switch_too.world = dict(rows=ready("PRF-001"), lanes=1)


def test_errors_resume_and_a_lost_conversation_starts_again(w):
    w.behave("PRF-001", "crash", "silent", "lost", "done")
    w.start()
    w.until(w.finished)
    calls = w.calls("PRF-001")
    assert [bool(c["resume"]) for c in calls] == [False, True, True, False], calls
    assert "Resume PRF-001" in calls[3]["prompt"] and w.landed() == ["PRF-001"]


test_errors_resume_and_a_lost_conversation_starts_again.world = dict(rows=ready("PRF-001"), lanes=1)


def test_a_row_that_never_ends_fails_its_lane_only(w):
    w.behave("PRF-001", "silent")
    w.start()
    w.until(w.finished)
    lanes = w.status()["lanes"]
    assert lanes["A"]["phase"] == "failed" and "did not finish" in lanes["A"]["detail"]
    assert w.landed() == ["INT-001"], w.events()


test_a_row_that_never_ends_fails_its_lane_only.world = dict(rows=ready("PRF-001", "INT-001"), preferences="PRF-001\tA\nINT-001\tB\n")


def test_conflicts_go_back_to_the_session(w):
    w.behave("PRF-001", "wait")
    w.behave("PRF-002", "wait")
    w.start()
    w.until(lambda: len(w.calls()) == 2)
    (w.base / "go").touch()
    w.until(w.finished)
    assert sorted(w.landed()) == ["PRF-001", "PRF-002"], w.events()
    assert "repair 1: the rebase is not finished" in w.events()
    assert w.git("--git-dir", str(w.base / "remote.git"), "show", "main:shared") == "both\n"


test_conflicts_go_back_to_the_session.world = dict(rows=ready("PRF-001", "PRF-002"), shared=True)


def test_a_failing_gate_goes_back_to_the_session(w):
    w.behave("PRF-001", "badgate", "done")
    w.start()
    w.until(w.finished)
    assert w.landed() == ["PRF-001"] and "repair 1: the full gate failed" in w.events(), w.events()


test_a_failing_gate_goes_back_to_the_session.world = dict(rows=ready("PRF-001"), lanes=1)


def test_a_blocked_row_is_parked_and_comes_back(w):
    w.behave("PRF-001", "blocked", "done")
    w.start()
    w.until(w.finished)
    assert w.landed() == ["PRF-002"] and "PRF-001" in w.status()["parked"], w.events()
    w.lane("unpark", "PRF-001")
    w.start()
    w.until(w.finished)
    assert w.landed() == ["PRF-002", "PRF-001"], w.events()
    assert "half" in w.git("--git-dir", str(w.base / "remote.git"), "show", "main:wip")


test_a_blocked_row_is_parked_and_comes_back.world = dict(rows=ready("PRF-001", "PRF-002"), lanes=1)


def test_secrets_and_approvals_are_never_pushed(w):
    w.behave("PRF-001", "secret")
    w.behave("PRF-002", "approve")
    w.start()
    w.until(w.finished)
    details = [l["detail"] for l in w.status()["lanes"].values()]
    assert w.landed() == [] and any("secret" in d for d in details) and any("approval" in d for d in details), details
    assert "lin_api" not in w.events()


test_secrets_and_approvals_are_never_pushed.world = dict(rows=ready("PRF-001", "PRF-002"))


def test_status_tells_work_from_review_and_its_round(w):
    logs = w.state / "logs"
    logs.mkdir(parents=True)
    log = logs / "A-PRF-001-20261227-090000.jsonl"
    state = {"phase": "working", "row": "PRF-001", "pid": os.getpid(), "started": time.time(), "provider": "subscription", "cost": 0, "log": str(log)}
    (w.state / "lane-A.json").write_text(json.dumps(state))
    now = time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(time.time() - 300))
    known = {"b": "Behavior review of PRF-001", "r": "PRF-001 rust review, round 1", "x": "Find the callers"}

    def says(*events, to=log):
        with open(to, "a") as out:
            for event in events:
                out.write(json.dumps({"type": "system", "written_at": now, **event}) + "\n")
        lane = w.status()["lanes"]["A"]
        return lane["review"] and [lane["review"][k] for k in ("round", "full_rounds", "fix_checks", "reading", "reviewers")]

    running = lambda *ids: {"subtype": "background_tasks_changed", "tasks": [{"task_id": i, "task_type": "local_agent"} for i in ids]}
    start = lambda i, text=None: {"subtype": "task_started", "task_type": "local_agent", "task_id": i, "description": text or known[i]}
    ended = lambda i: {"subtype": "task_notification", "task_id": i, "status": "completed"}
    # A helper is no reviewer.
    assert says(running("x"), start("x"), running()) is None
    line = lambda *args: next(l for l in w.lane("status", *args).splitlines() if l.startswith("A "))
    assert re.fullmatch(r"A +PRF-001 +in progress +- +0h 00m +- +subscription", line()), line()
    assert says(running("b"), start("b"), running("b", "r"), start("r")) == [1, 1, 0, 2, 2]
    assert re.search(r" review +round 1, full: 2 of 2 reviewing 5m ", line()), line()
    # A message to a reviewer at work is no new round; one report is not all.
    assert says(start("b"), ended("r")) == [1, 1, 0, 1, 2]
    assert says(running()) == [1, 1, 0, 0, 2]
    assert "round 1, full: fixing 5m" in line(), line()
    # The reviewers asked again: the first fix check, then a second of one.
    assert says(running("b"), start("b"), running("b", "r"), start("r"), running("r")) == [2, 1, 1, 1, 2]
    assert says(running(), running("r"), start("r")) == [3, 1, 2, 1, 1]
    assert "round 3, fix check 2: 1 of 1 reviewing" in line(), line()
    # A resumed session has a new log and none of the old reviewers; a fresh one may do the check.
    later = logs / "B-PRF-001-20261227-100000.jsonl"
    assert says(running(), to=later) == [3, 1, 2, 0, 1]
    assert says(running("n"), start("n", "PRF-001 rust fix check"), to=later) == [4, 1, 3, 1, 1]
    # A second full round, which the rules do not allow, is told as one.
    assert says(running(), start("m", "PRF-001 rust review again"), to=later) == [2, 2, 0, 1, 1]
    # Another row's log is not read, and the landing keeps its own word.
    (w.state / "lane-A.json").write_text(json.dumps({**state, "phase": "gate"}))
    assert re.fullmatch(r"A +PRF-001 +gate +- +0h 00m +- +subscription", line()), line()
    # The last step only with -v, a silent session without it.
    with open(log, "a") as out:
        out.write(json.dumps({"type": "assistant", "message": {"content": [{"type": "text", "text": "thinking aloud"}]}}) + "\n")
    assert "thinking aloud" in w.lane("status", "-v") and "thinking aloud" not in w.lane("status")
    (w.state / "lane-A.json").write_text(json.dumps({**state, "cost": 3.456, "provider": "bedrock"}))
    os.utime(log, (time.time() - 1500,) * 2)
    text = w.lane("status")
    assert "$3.46  bedrock" in text and "A: nothing new in its session for 25 min" in text, text
    (w.state / "lane-A.json").write_text(json.dumps({**state, "phase": "stopped"}))


test_status_tells_work_from_review_and_its_round.world = dict(rows=ready("PRF-001"), lanes=1)


def test_a_resumed_session_is_paid_once(w):
    # Its total holds what the runs before it cost; another session's adds up.
    logs = w.state / "logs"
    logs.mkdir(parents=True)

    def ran(name, session, *totals):
        events = [{"type": "system", "subtype": "init", "session_id": session}]
        events += [{"type": "result", "session_id": session, "total_cost_usd": total} for total in totals]
        (logs / name).write_text("".join(json.dumps(event) + "\n" for event in events))

    ran("A-PRF-001-20261227-090000.jsonl", "one", 40.0, 42.46, 42.46)
    ran("A-PRF-001-20261227-110000.jsonl", "one", 44.0)
    ran("B-PRF-001-20261227-120000.jsonl", "two", 1.5)
    ran("A-PRF-0010-20261227-120000.jsonl", "three", 100.0)
    state = {"phase": "working", "row": "PRF-001", "pid": os.getpid(), "started": time.time(), "provider": "subscription", "cost": 87.96}
    (w.state / "lane-A.json").write_text(json.dumps(state))
    # PRF-001 as a lane of the old sum wrote it, and a row whose logs are gone.
    (w.state / "summary.tsv").write_text("".join(f"2026-12-27 12:06\tA\t{row}\t183\t87.96\tsubscription\tabc\n" for row in ("PRF-001", "PRF-002")))
    seen = w.status()
    assert seen["lanes"]["A"]["cost"] == 45.5, seen["lanes"]["A"]
    assert [line.split("\t")[4] for line in seen["landed"]] == ["45.5", "87.96"], seen["landed"]
    (w.state / "lane-A.json").write_text(json.dumps({**state, "phase": "stopped"}))


test_a_resumed_session_is_paid_once.world = dict(rows=ready("PRF-001"), lanes=1)


def test_times_are_the_viewers(w):
    # The logs hold the time of the machine the lanes run on.
    w.env["TZ"] = "UTC"
    w.state.mkdir(parents=True, exist_ok=True)
    (w.state / "summary.tsv").write_text("2026-12-30 02:59\tA\tPRF-001\t60\t1.5\tbedrock\tabc\n")
    (w.state / "events.log").write_text("2026-12-30 02:59:14 A PRF-001: landing\n2026-07-01 02:00:00 A PRF-002: landing\nnot a time\n2026-99-99 00:00:00 x\n")
    (w.state / "subscription.json").write_text(json.dumps({"until": 4102444800}))  # 2100-01-01 00:00 UTC
    text = w.lane("status")
    assert "LANDED (UTC)" in text and "2026-12-30 02:59 " in text and "until 2100-01-01 00:00\n" in text, text
    w.env["LANES_TZ"] = "America/Los_Angeles"
    text = w.lane("status")
    assert re.search(r"LANDED \(P[SD]T\)", text) and "2026-12-29 18:59 " in text and "until 2099-12-31 16:00\n" in text, text
    # Each time by its own date's offset; what is no time as it is.
    assert w.lane("events") == ("2026-12-29 18:59:14 A PRF-001: landing\n2026-06-30 19:00:00 A PRF-002: landing\n"
                                "not a time\n2026-99-99 00:00:00 x\n"), w.lane("events")
    assert w.lane("events", "-n", "1") == "2026-99-99 00:00:00 x\n"
    w.env["LANES_TZ"] = "No/Such"
    assert "LANDED (UTC)" in w.lane("status")
    # The machine typed on sends its own zone to the host.
    (w.base / "home/.config/submilli-lanes").mkdir(parents=True)
    (w.base / "home/.config/submilli-lanes/ssh").write_text("host\n")
    (w.base / "ssh").write_text("#!/bin/sh\necho \"$@\"\n")
    (w.base / "ssh").chmod(0o755)
    env = {**w.env, "PATH": f"{w.base}:{w.env['PATH']}", "TZ": "America/Los_Angeles"}
    sent = subprocess.run([sys.executable, "scripts/lanes.py", "status"], cwd=w.root, env=env, capture_output=True, text=True, timeout=30).stdout
    assert " LANES_TZ=America/Los_Angeles && " in sent and sent.endswith("--local status\n"), sent


test_times_are_the_viewers.world = dict(rows=ready("PRF-001"), lanes=1)


def test_a_short_disk_clears_the_lanes_own_build_output(w):
    spec = importlib.util.spec_from_file_location("lanes_under_test", HERE / "lanes.py")
    lanes = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(lanes)
    said, trees = [], w.base / "trees"
    config = {"dir": str(trees), "min_free_gb": 60}
    store = types.SimpleNamespace(root=w.root, read=lambda name, default: config if name == "config" else default,
                                  event=lambda lane, text: said.append((lane, text)))
    lane = lanes.Lane(store, "A")
    # What each folder holds, in GB: the fake disk has 50 free beside what is cleared.
    sizes = {"quick": 5, "debug": 3, "parity": 20, "release": 1}

    def build(name):
        for size in (*sizes, "conformance"):
            (trees / name / "target" / size).mkdir(parents=True, exist_ok=True)

    def left(name):
        return {p.name for p in (trees / name / "target").iterdir()}

    def usage(_, base=50):
        return types.SimpleNamespace(free=(base + sum(s for n, s in sizes.items() if not (trees / "A/target" / n).exists())) * 2**30)

    build("A"), build("B")
    lanes.shutil = types.SimpleNamespace(rmtree=shutil.rmtree, disk_usage=lambda p: usage(p, 60))
    lane.enough_disk()
    assert left("A") == {*sizes, "conformance"} and not said, said
    # Short, and the first group is enough; another lane's output is never touched.
    lanes.shutil.disk_usage = lambda p: usage(p, 52)
    lane.enough_disk()
    assert left("A") == {"parity", "release", "conformance"}, left("A")
    assert said == [("A", "only 52 GB free on the disk: cleared quick, debug of its own target/")], said
    # The second group goes only where the first was not enough.
    build("A")
    lanes.shutil.disk_usage = usage
    lane.enough_disk()
    assert left("A") == {"conformance"} and len(said) == 3, (left("A"), said)
    assert left("B") == {*sizes, "conformance"}, left("B")
    # Nothing left to clear: the lane fails, as before.
    lanes.shutil.disk_usage = lambda p: usage(p, 10)
    try:
        lane.enough_disk()
        raise AssertionError("a full disk is no error")
    except lanes.LaneError as error:
        assert str(error) == "only 39 GB free on the disk", error
    # A `target` that is a link elsewhere is left alone.
    shutil.rmtree(trees / "A/target")
    (trees / "A/target").symlink_to(trees / "B/target")
    lanes.shutil.disk_usage = lambda p: types.SimpleNamespace(free=0)
    try:
        lane.enough_disk()
        raise AssertionError("a full disk is no error")
    except lanes.LaneError:
        assert left("B") == {*sizes, "conformance"}, left("B")


test_a_short_disk_clears_the_lanes_own_build_output.world = dict(rows=ready("PRF-001"), lanes=1)


def run(name, test):
    directory, world = tempfile.mkdtemp(prefix="lanes-selftest-"), None
    try:
        world = World(directory, **test.world)
        test(world)
        return name, None
    except Exception:
        return name, traceback.format_exc() + (world.events() if world and (world.state / "events.log").exists() else "")
    finally:
        if world and world.state.exists():
            (world.state / "stop-now").touch()
            end = time.time() + 8
            while time.time() < end and not world.finished():
                time.sleep(0.1)
        shutil.rmtree(directory, ignore_errors=True)


def main():
    tests = {n: t for n, t in globals().items() if n.startswith("test_") and (not sys.argv[1:] or n in sys.argv[1:])}
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        results = list(pool.map(lambda item: run(*item), tests.items()))
    failed = [r for r in results if r[1]]
    for name, why in failed:
        print(f"FAILED {name}\n{why}")
    print(f"lanes: {len(results) - len(failed)} of {len(results)} tests pass")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
