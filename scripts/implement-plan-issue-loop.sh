#!/usr/bin/env bash
# One fresh agent session (Claude or Codex) per plan issue; the skill owns
# implementation and review. Adapted from submilli-tsc2's loop: resumes an
# unfinished issue instead of stopping, verifies with the conformance floor,
# and records time and cost per session.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/implement-plan-issue-loop.sh [options] [-- extra agent arguments]

Options:
  -a, --agent AGENT    claude or codex (default: claude)
  -n, --max N          Maximum sessions this run (default: 5)
  -m, --model MODEL    Model (default: claude-fable-5-2 for claude,
                       global.anthropic.claude-opus-5-5 with --bedrock,
                       gpt-6-astra for codex)
      --bedrock        Claude on Amazon Bedrock (see "Bedrock" below)
  -e, --effort LEVEL   Reasoning effort (default: high)
  -p, --permission M   Permission mode. Claude default: auto.
                       Codex default: auto (--approve-for-me: on-request
                       approvals reviewed automatically, workspace-write
                       sandbox). Codex also accepts a sandbox mode:
                       read-only, workspace-write, danger-full-access.
      --max-resumes N  Sessions that may resume the same unfinished issue in
                       a row before the loop stops (default: 2)
      --quick          Verify each committed issue with scripts/check.sh
                       only, without --conformance
      --heartbeat MIN  Minutes between heartbeat lines (default: 5)
      --stall MIN      Warn when nothing moved for this long (default: 20)
      --min-free-gb N  Stop before a session when the disk holding the
                       repository has less than N GB free (default: 40)
      --keep-scratch   Keep a finished row's scratch directories and build
                       artifacts (by default ~/scratch-<row> and its
                       reviewers' ~/scratch-<row>-*, e.g. ~/scratch-prf019
                       and ~/scratch-prf019-rev-rust3, are deleted once the
                       row is committed and verified, with the files of
                       target/*/deps no build has read for two days)
      --note FILE      The operator's instructions, appended to the first
                       session's prompt (a redesign decided while the loop
                       was stopped); later sessions get the plain prompt
  -h, --help           Show this help

Each session works on one issue of docs/plan.md. If a row is `In progress`
or `Review`, the session resumes it in place (its uncommitted changes and
work item are kept); otherwise the tree must be clean and the session starts
the first `Ready` row. Claude runs /implement-plan-issue; Codex is told to
follow .agents/skills/implement-plan-issue/SKILL.md (`codex exec`).

A session must end with the issue Done and committed, or report it blocked.
The loop stops on: a blocked or unconfirmed issue that has used its resumes,
a dirty tree after a Done report, no new commit, a rewritten history, a
session that wrote an approval into docs/contract-divergences.md (only the
operator approves, D-022), a failing scripts/check.sh, no Ready issue, or the
session limit. An issue blocked on a `Proposed` contract divergence resumes
after the operator approves or rejects the row. After each session the loop
lists the rows still awaiting the operator. It never
pushes. Logs go under the Git directory, outside the working tree; each
session adds a line to summary.tsv there (issue, mode, outcome, minutes,
turns, cost, commit).

Progress: every tool call of the session (and, for Claude, of its foreground
subagents; for Codex, every command, file change and message) prints one
timestamped line. A heartbeat line every --heartbeat minutes shows the time
since the session's last event, the changed paths in the tree, and each
background subagent (reviewers) active in that window with its last tool
call. When the session, its subagents and the tree have all been still for
--stall minutes, the heartbeat prints a STALL warning; it never kills the
session.

Background subagents: the session waits for them before exiting
(CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0 unless already set); headless Claude
otherwise stops them 10 minutes after its last turn, losing their reports.

Codex permissions: auto is --approve-for-me (workspace-write sandbox,
approval requests reviewed automatically); it conflicts with --sandbox, so an
explicit -p sandbox mode is the way to run without automatic review. Under
workspace-write the session may also write the Git directory (to commit) and
the cargo home; the network stays off (pass
`-- -c sandbox_workspace_write.network_access=true` to allow it).

Bedrock: --bedrock sets, for the loop's sessions only,
CLAUDE_CODE_USE_BEDROCK=1, the global cross-region inference profiles
ANTHROPIC_DEFAULT_OPUS_MODEL=global.anthropic.claude-opus-5-5,
ANTHROPIC_DEFAULT_SONNET_MODEL=global.anthropic.claude-sonnet-5-5 and
ANTHROPIC_DEFAULT_HAIKU_MODEL=global.anthropic.claude-haiku-5-5 (so subagents
and background tasks get the current models, not Bedrock's older defaults),
and CLAUDE_CODE_DISABLE_MODEL_ACCESS_FALLBACK=1 (a refused model fails the
session instead of switching models). Each of these that is already set in
the environment is kept. Credentials and region come from the AWS
environment as usual (AWS_PROFILE, AWS_REGION, AWS_BEARER_TOKEN_BEDROCK, ...);
with an SSO profile, run `aws sso login` first, since a session cannot answer
a login prompt. Claude only.

Exit codes: 0 = plan complete or limit reached; 2 = bad arguments; 3 = stopped.
USAGE
}

fail() { echo "$*" >&2; exit 3; }
argument_error() { echo "$*" >&2; exit 2; }

agent=claude
max_sessions=5
model=
effort=high
permission=
max_resumes=2
quick=false
bedrock=false
heartbeat_minutes=5
stall_minutes=20
note_file=
min_free_gb=40
keep_scratch=false
extra_args=()
while (($#)); do
  case $1 in
    -a | --agent | -n | --max | -m | --model | -e | --effort | -p | --permission | --max-resumes | --heartbeat | --stall | --note | --min-free-gb)
      (($# >= 2)) && [[ -n $2 ]] || argument_error "$1 needs a value"
      case $1 in
        -a | --agent) agent=$2 ;;
        -n | --max) max_sessions=$2 ;;
        -m | --model) model=$2 ;;
        -e | --effort) effort=$2 ;;
        -p | --permission) permission=$2 ;;
        --max-resumes) max_resumes=$2 ;;
        --heartbeat) heartbeat_minutes=$2 ;;
        --stall) stall_minutes=$2 ;;
        --note) note_file=$2 ;;
        --min-free-gb) min_free_gb=$2 ;;
      esac
      shift 2 ;;
    --quick) quick=true; shift ;;
    --keep-scratch) keep_scratch=true; shift ;;
    --bedrock) bedrock=true; shift ;;
    -h | --help) usage; exit 0 ;;
    --) shift; extra_args=("$@"); break ;;
    *) argument_error "unknown argument: $1 (use --help)" ;;
  esac
done
note=
if [[ -n $note_file ]]; then
  [[ -f $note_file && -r $note_file ]] || argument_error "--note: cannot read $note_file"
  note=$(<"$note_file")
  [[ -n ${note//[[:space:]]/} ]] || argument_error "--note: $note_file is empty"
fi
if $bedrock; then
  [[ $agent == claude ]] || argument_error '--bedrock needs --agent claude'
  export CLAUDE_CODE_USE_BEDROCK=1
  export ANTHROPIC_DEFAULT_OPUS_MODEL=${ANTHROPIC_DEFAULT_OPUS_MODEL:-global.anthropic.claude-opus-5-5}
  export ANTHROPIC_DEFAULT_SONNET_MODEL=${ANTHROPIC_DEFAULT_SONNET_MODEL:-global.anthropic.claude-sonnet-5-5}
  export ANTHROPIC_DEFAULT_HAIKU_MODEL=${ANTHROPIC_DEFAULT_HAIKU_MODEL:-global.anthropic.claude-haiku-5-5}
  export CLAUDE_CODE_DISABLE_MODEL_ACCESS_FALLBACK=${CLAUDE_CODE_DISABLE_MODEL_ACCESS_FALLBACK:-1}
  model=${model:-$ANTHROPIC_DEFAULT_OPUS_MODEL}
fi
case $agent in
  claude) model=${model:-claude-fable-5-2}; permission=${permission:-auto} ;;
  codex)
    model=${model:-gpt-6-astra}
    permission=${permission:-auto}
    case $permission in
      auto | read-only | workspace-write | danger-full-access) ;;
      *) argument_error "--permission for codex must be auto, read-only, workspace-write, or danger-full-access" ;;
    esac ;;
  *) argument_error "--agent must be claude or codex, not $agent" ;;
esac
[[ $max_sessions =~ ^[1-9][0-9]{0,3}$ ]] || argument_error '--max must be 1..9999'
[[ $max_resumes =~ ^[0-9]{1,2}$ ]] || argument_error '--max-resumes must be 0..99'
[[ $heartbeat_minutes =~ ^[1-9][0-9]{0,2}$ ]] || argument_error '--heartbeat must be 1..999 minutes'
[[ $stall_minutes =~ ^[1-9][0-9]{0,3}$ ]] || argument_error '--stall must be 1..9999 minutes'

# Headless Claude stops background tasks (the independent reviewers) 10
# minutes after its last turn unless this is 0; the reviews must finish.
export CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=${CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS:-0}

cd "$(dirname "${BASH_SOURCE[0]}")/.."
git rev-parse --verify HEAD >/dev/null 2>&1 || fail 'Not a Git repository with a commit'
git_dir=$(git rev-parse --absolute-git-dir)
[[ -f .agents/skills/implement-plan-issue/SKILL.md ]] || fail 'Repository skill is missing'
if [[ $agent == claude ]]; then
  [[ -f .claude/commands/implement-plan-issue.md ]] || fail 'Claude command is missing'
fi
[[ -x scripts/check.sh ]] || fail 'scripts/check.sh is missing or not executable'
command -v "$agent" >/dev/null || fail "$agent CLI not found on PATH"
command -v cargo >/dev/null || fail 'cargo not found on PATH'
command -v jq >/dev/null || fail 'jq not found on PATH (renders session progress)'

[[ $min_free_gb =~ ^[0-9]+$ ]] || argument_error "--min-free-gb needs a whole number of GB"

# Free space, in GB, on the disk that holds the repository (the scratch
# directories and every target directory are on it too).
free_gb() { df -Pk . | awk 'NR == 2 {print int($4 / 1048576)}'; }

# A row's scratch directory: the reviewers' and probes' builds, 2 to 19 GB
# each, left behind by every row (the disk filled during PRF-022).
remove_scratch() {
  local id=$1 lower dir size
  lower=$(printf '%s' "$id" | tr '[:upper:]' '[:lower:]')
  # The row's own directory and its reviewers' (scratch-prf020-rev-rust3).
  for dir in "$HOME/scratch-${lower//-/}" "$HOME/scratch-$lower" \
    "$HOME/scratch-${lower//-/}"-* "$HOME/scratch-$lower"-*; do
    [[ -d $dir && ! -L $dir ]] || continue
    size=$(du -sh "$dir" 2>/dev/null | awk '{print $1}')
    rm -rf -- "$dir" && echo "Removed $dir (${size:-?}) after $id."
  done
  # Compiled artifacts no build has read for two days (old hashes of test
  # binaries and crates). Only `deps`: cargo rebuilds a missing output there,
  # unlike a build script's `out` directory.
  local before after
  before=$(free_gb)
  find target -path '*/deps/*' -type f -atime +2 -delete 2>/dev/null || true
  after=$(free_gb)
  ((after <= before)) || echo "Pruned target/*/deps of artifacts unread for two days: $((after - before)) GB freed."
}

tree_is_clean() { [[ -z $(git status --porcelain --untracked-files=all) ]]; }
require_clean_tree() {
  tree_is_clean || fail 'Working tree is not clean and no issue is In progress or Review; resolve pending work before restarting.'
}

# Issue rows of the plan table: "<ID> <Status>" (a two-word status keeps its
# first word, so `In progress` prints as `In`).
plan_rows() {
  awk -F '|' '
    { id=$2; status=$3; gsub(/^[ \t]+|[ \t]+$/, "", id); gsub(/^[ \t]+|[ \t]+$/, "", status) }
    id ~ /^[A-Z]+-[0-9]+$/ { print id, status }
  ' docs/plan.md
}
# The full status of one row (`In progress`, not `In`).
row_status() {
  awk -F '|' -v want="$1" '
    { id=$2; status=$3; gsub(/^[ \t]+|[ \t]+$/, "", id); gsub(/^[ \t]+|[ \t]+$/, "", status) }
    id == want { print status; exit }
  ' docs/plan.md
}

# One line per session event worth seeing, read from Claude's stream-json or
# Codex's --json events. Lines that are not JSON are skipped, so a stray line
# cannot stop the progress view.
claude_progress_filter='
  def short: tostring | .[0:600] | gsub("\\s+"; " ") | .[0:150];
  (now | strflocaltime("%H:%M:%S")) as $t
  | (if .parent_tool_use_id then "  sub " else "" end) as $who
  | if .type == "assistant" then
      .message.content[]?
      | if .type == "tool_use" then
          "\($t) \($who)\(.name): \((.input.description // .input.command // .input.file_path
             // .input.pattern // .input.skill // .input) | short)"
        elif .type == "text" then "\($t) \($who)says: \(.text | short)"
        else empty end
    elif .type == "system" and .subtype != "init" then
      "\($t) \($who)event \(.subtype // "?"): \((.summary // .description // .status // "") | short)"
    elif .type == "result" then
      "\($t) session ended: \(.subtype), \((.duration_ms // 0) / 60000 | floor) min, \(.num_turns // "?") turns"
    else empty end'
codex_progress_filter='
  def short: tostring | .[0:600] | gsub("\\s+"; " ") | .[0:150];
  (now | strflocaltime("%H:%M:%S")) as $t
  | if .type == "item.started" and .item.type == "command_execution" then
      "\($t) run: \(.item.command | short)"
    elif .type == "item.completed" then
      .item as $i
      | if $i.type == "agent_message" then "\($t) says: \($i.text | short)"
        elif $i.type == "command_execution" and ($i.exit_code // 0) != 0 then
          "\($t) exit \($i.exit_code): \($i.command | short)"
        elif $i.type == "file_change" then
          "\($t) edit: \([$i.changes[]? | "\(.kind) \(.path)"] | join(", ") | short)"
        elif $i.type == "mcp_tool_call" then "\($t) tool: \($i.server).\($i.tool)"
        elif $i.type == "error" then "\($t) error: \($i.message | short)"
        elif $i.type == "command_execution" or $i.type == "reasoning" or $i.type == "todo_list" then empty
        else "\($t) \($i.type)" end
    elif .type == "turn.completed" then
      "\($t) turn completed: \(.usage.output_tokens // "?") output tokens"
    elif .type == "turn.failed" then "\($t) turn failed: \(.error.message // "" | short)"
    elif .type == "error" then "\($t) error: \(.message // "" | short)"
    else empty end'

# Shows the progress lines of a session's raw events ($1, filtered by $2)
# until killed. The agent writes its events to the file, never to this
# view, so a view that falls behind (a slow terminal, a long event) cannot
# make the agent drop the end of its output, its final status line with it.
follow() {
  local stream=$1 filter=$2 reader=''
  trap 'pkill -P "$reader" 2>/dev/null; kill "$reader" 2>/dev/null; exit 0' TERM
  # A subshell, so its pid names the pipeline's processes for the trap.
  (tail -n +1 -f "$stream" | jq -Rr --unbuffered "fromjson? | $filter") &
  reader=$!
  wait "$reader" || true
}

# Last-modified time of a file in epoch seconds (BSD and GNU date).
mtime() { date -r "$1" +%s 2>/dev/null || echo 0; }

# Prints a heartbeat every $heartbeat_minutes until killed. $1 is the
# session's stream-json file. Subagent transcripts are found through the
# session id in that stream, under Claude's project directory; when they are
# not there the heartbeat still reports the session and the tree.
heartbeat() {
  local stream=$1 started=$SECONDS quiet_since=$SECONDS
  local project_dir=$HOME/.claude/projects/$(pwd | sed 's/[^A-Za-z0-9]/-/g')
  local last_tree='' session='' now idle tree active line sleeper=''
  # Sleep in the background and wait for it, so a TERM from the loop runs this
  # trap at once and the sleep does not outlive the heartbeat holding the
  # loop's output pipe open.
  trap 'kill "$sleeper" 2>/dev/null; exit 0' TERM
  while :; do
    sleep $((heartbeat_minutes * 60)) &
    sleeper=$!
    wait "$sleeper" || true
    now=$(date +%s)
    [[ -n $session || $agent != claude ]] ||
      session=$(jq -Rr 'fromjson? | select(.type == "system" and .subtype == "init") | .session_id' "$stream" 2>/dev/null | head -n 1)
    idle=$(( (now - $(mtime "$stream")) / 60 ))
    tree=$(git status --porcelain --untracked-files=all | LC_ALL=C sort | cksum)
    echo "$(date +%H:%M:%S) heartbeat: $(( (SECONDS - started) / 60 )) min in, last session event ${idle} min ago, $(git status --porcelain --untracked-files=all | wc -l | tr -d ' ') changed paths"
    active=0
    if [[ -n $session && -d $project_dir/$session/subagents ]]; then
      while IFS= read -r transcript; do
        active=$((active + 1))
        line=$(jq -Rr 'fromjson? | select(.type == "assistant") | .message.content[]?
            | select(.type == "tool_use") | "\(.name): \((.input.description // .input.command // .input.file_path // .input.pattern // .input)
            | tostring | gsub("\\s+"; " ") | .[0:110])"' "$transcript" 2>/dev/null | tail -n 1)
        echo "    subagent $(basename "$transcript" .jsonl) active, $(jq -Rc 'fromjson? | select(.type == "assistant") | .message.content[]? | select(.type == "tool_use")' "$transcript" 2>/dev/null | wc -l | tr -d ' ') tool calls, last: ${line:-none yet}"
      done < <(find "$project_dir/$session/subagents" -name '*.jsonl' -mmin "-$heartbeat_minutes" 2>/dev/null | LC_ALL=C sort)
    fi
    if ((idle < heartbeat_minutes || active > 0)) || [[ $tree != "$last_tree" ]]; then
      quiet_since=$SECONDS
    elif (( (SECONDS - quiet_since) / 60 >= stall_minutes )); then
      echo "    STALL: no session event, subagent activity or tree change for $(( (SECONDS - quiet_since) / 60 )) min; inspect, then interrupt if needed (the loop does not kill it)"
    fi
    last_tree=$tree
  done
}

lock_dir=$git_dir/implement-plan-issue-loop.lock
mkdir "$lock_dir" 2>/dev/null || fail "Loop lock exists: $lock_dir (remove only if no loop is running)"
trap 'rmdir "$lock_dir"' EXIT
trap 'echo "Interrupted; inspect pending work before restarting." >&2; exit 130' INT
trap 'echo "Terminated; inspect pending work before restarting." >&2; exit 143' TERM
log_dir=$(mktemp -d "$git_dir/implement-plan-issue-logs.$(date +%Y%m%d-%H%M%S).XXXXXX")
summary=$log_dir/summary.tsv
printf 'session\tissue\tmode\toutcome\tminutes\tturns\tcost_usd\tcommit\n' >"$summary"
echo "Logs: $log_dir"

check_args=(--conformance)
[[ $quick == false ]] || check_args=()

last_issue=''
resumes=0
for ((session_number = 1; session_number <= max_sessions; session_number++)); do
  free=$(free_gb)
  [[ -z $free ]] || ((free >= min_free_gb)) ||
    fail "Only ${free} GB free on this disk (--min-free-gb $min_free_gb); free space (old ~/scratch-* directories, target directories) and restart"
  rows=$(plan_rows)
  [[ -n $rows ]] || fail 'No issue rows found in docs/plan.md'
  active=$(printf '%s\n' "$rows" | awk '$2 == "In" || $2 == "Review" {print $1}')
  active_count=$(printf '%s\n' "$active" | awk 'NF {n++} END {print n + 0}')
  ((active_count <= 1)) || fail "More than one issue is In progress or Review: $(echo $active)"
  if [[ -n $active ]]; then
    issue=$active
    mode=resume
    if [[ $issue == "$last_issue" ]]; then resumes=$((resumes + 1)); else resumes=1; fi
    ((resumes <= max_resumes)) ||
      fail "$issue is still unfinished after $max_resumes resumed sessions; inspect docs/work-items/$issue.md"
  else
    require_clean_tree
    issue=$(printf '%s\n' "$rows" | awk '$2 == "Ready" {print $1; exit}')
    if [[ -z $issue ]]; then
      if printf '%s\n' "$rows" | awk '$2 != "Done" {found=1} END {exit !found}'; then
        fail 'No Ready issue; the plan still contains unfinished or blocked work'
      fi
      echo 'Plan complete.'
      exit 0
    fi
    mode=new
    resumes=0
  fi
  last_issue=$issue

  before=$(git rev-parse HEAD)
  log=$log_dir/session-$session_number-$issue.log
  case $agent in
    claude) invocation=/implement-plan-issue ;;
    codex) invocation='Use the implement-plan-issue skill: read .agents/skills/implement-plan-issue/SKILL.md and follow it.' ;;
  esac
  if [[ $mode == resume ]]; then
    task="Resume $issue from docs/plan.md. It is already $(row_status "$issue"); keep its uncommitted changes, its work item docs/work-items/$issue.md and the review base recorded there, and continue from its current state."
  else
    task="Implement exactly $issue from docs/plan.md."
  fi
  prompt="$invocation

$task Use the repository skill and AGENTS.md.
Do not begin a second issue in this invocation. Keep every gate and the
required independent reviews. Do not push. Continue through implementation,
repairs, gates, reviews and commit. Missing code, review findings, elapsed time
and context compaction are remaining work, not blockers. Stop as Blocked only
for a verified external prerequisite after reasonable remedies and independent
work are exhausted; keep the work and record the evidence, remedies and
external action needed. Do not commit incomplete work to let the loop continue.

The last line of your final response must be exactly one of:
PLAN-ISSUE-STATUS: done $issue
PLAN-ISSUE-STATUS: blocked $issue
Use done only after $issue is Done, committed, and the working tree is clean."
  if [[ -n $note ]] && ((session_number == 1)); then
    prompt="$prompt

The operator's note for this session (it comes before the default course
above where they differ; the status line rule still holds):

$note"
    echo "Operator note from $note_file added to session 1's prompt."
  fi

  stream=$log_dir/session-$session_number-$issue.jsonl
  started=$SECONDS
  echo "=== plan: session $session_number/$max_sessions ($mode $issue, $agent $model, effort $effort, permission $permission) started $(date +%H:%M:%S); raw events: $stream ==="
  : >"$stream"
  heartbeat "$stream" &
  heartbeat_pid=$!
  set +e
  : >"$log"
  case $agent in
    claude)
      follow "$stream" "$claude_progress_filter" &
      follow_pid=$!
      claude -p --model "$model" --effort "$effort" --permission-mode "$permission" \
        --output-format stream-json --verbose ${extra_args[@]+"${extra_args[@]}"} "$prompt" </dev/null \
        >"$stream" 2>"$log.stderr"
      codes=($?) ;;
    codex)
      # --approve-for-me sets workspace-write itself and conflicts with --sandbox.
      # The final response goes to the log (-o), which carries the status line.
      codex_permissions=(--approve-for-me)
      [[ $permission == auto ]] || codex_permissions=(--sandbox "$permission")
      codex_roots=()
      [[ $permission == read-only || $permission == danger-full-access ]] ||
        codex_roots=(-c "sandbox_workspace_write.writable_roots=[\"$git_dir\", \"${CARGO_HOME:-$HOME/.cargo}\"]")
      follow "$stream" "$codex_progress_filter" &
      follow_pid=$!
      codex exec --model "$model" -c "model_reasoning_effort=\"$effort\"" \
        "${codex_permissions[@]}" "${codex_roots[@]+"${codex_roots[@]}"}" \
        --json -o "$log" ${extra_args[@]+"${extra_args[@]}"} "$prompt" </dev/null \
        >"$stream" 2>"$log.stderr"
      codes=($?) ;;
  esac
  set -e
  kill "$heartbeat_pid" "$follow_pid" 2>/dev/null || true
  wait "$heartbeat_pid" "$follow_pid" 2>/dev/null || true
  [[ ! -s $log.stderr ]] || { echo "--- agent stderr ($log.stderr) ---"; cat "$log.stderr"; }
  minutes=$(( (SECONDS - started) / 60 ))
  turns=-
  cost=-
  if [[ $agent == claude ]]; then
    # Claude's final response, which carries the status line, is its result event.
    jq -Rr 'fromjson? | select(.type == "result") | .result // empty' "$stream" >"$log"
    turns=$(jq -Rr 'fromjson? | select(.type == "result") | .num_turns // "-"' "$stream" | tail -n 1)
    cost=$(jq -Rr 'fromjson? | select(.type == "result") | .total_cost_usd // "-"' "$stream" | tail -n 1)
  fi
  echo "--- final response ($log) ---"
  cat "$log"
  record() { printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$session_number" "$issue" "$mode" "$1" "$minutes" "${turns:--}" "${cost:--}" "$(git rev-parse --short HEAD)" >>"$summary"; }
  for code in "${codes[@]}"; do
    ((code == 0)) || { record "agent-exit-$code"; echo "$agent/logging failed (exit $code); stopping. Log: $log" >&2; exit "$code"; }
  done

  status=$(awk 'NF {last=$0} END {sub(/\r$/, "", last); print last}' "$log")
  after=$(git rev-parse HEAD)
  git merge-base --is-ancestor "$before" "$after" || { record rewrote-history; fail 'Session rewrote history; stopping'; }
  # Only the operator approves or rejects a contract divergence (D-022).
  if ! python3 scripts/check-plan.py --approvals-unchanged "$before"; then
    record approved-own-proposal
    fail "The session changed an approval in docs/contract-divergences.md; only the operator approves or rejects. Inspect and revert it."
  fi
  proposed=$(awk -F '|' '$2 ~ /CD-[0-9]+/ && $8 ~ /Proposed/ {gsub(/ /, "", $2); printf "%s ", $2}' docs/contract-divergences.md 2>/dev/null)
  [[ -z $proposed ]] || echo "Contract divergences awaiting the operator's decision: $proposed(docs/contract-divergences.md)"
  # A session whose final response was lost (no status line) but which set
  # the row Done and committed it is verified like a reported one.
  if [[ $status != "PLAN-ISSUE-STATUS: done $issue" && $before != "$after" &&
        $(row_status "$issue") == Done && $(git log -1 --format=%s) == "$issue: "* ]]; then
    echo "No done status line (status: ${status:-missing}), but $issue is Done and committed as '$(git log -1 --format=%s)'; verifying it."
    status="PLAN-ISSUE-STATUS: done $issue"
  fi
  if [[ $status != "PLAN-ISSUE-STATUS: done $issue" ]]; then
    case $(row_status "$issue") in
      'In progress' | Review)
        record "unfinished(${status:-no status})"
        echo "$issue is still $(row_status "$issue"); the next session resumes it (at most $max_resumes resumed sessions in a row)." ;;
      *)
        record "stopped(${status:-no status})"
        fail "Issue not confirmed done (status: ${status:-missing}); see $log" ;;
    esac
    continue
  fi
  tree_is_clean || { record dirty-after-done; fail "$issue reported done but the tree is dirty; see $log"; }
  [[ $before != "$after" ]] || { record no-commit; fail "No new commit for $issue; see $log"; }
  [[ $(row_status "$issue") == Done ]] || { record not-done-in-plan; fail "$issue is not Done in docs/plan.md"; }
  [[ -f docs/work-items/$issue.md ]] || { record no-work-item; fail "docs/work-items/$issue.md is missing"; }
  # Independent verification of the committed state, rather than trusting the report.
  if ! scripts/check.sh ${check_args[@]+"${check_args[@]}"} 2>&1 | tee "$log_dir/session-$session_number-$issue.check.log"; then
    record check-failed
    fail "scripts/check.sh failed after $issue; see $log_dir/session-$session_number-$issue.check.log"
  fi
  record done
  echo "=== $issue committed and verified: $(git rev-parse --short HEAD) ==="
  $keep_scratch || remove_scratch "$issue"
done

echo "Reached $max_sessions sessions; logs: $log_dir"
