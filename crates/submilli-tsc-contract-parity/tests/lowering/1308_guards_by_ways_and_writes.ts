// result: 0001100000000000,0001100000000000,0001000010000000,1110001,0011111111111100,1110001,1000,1000000000000000,0001100000000000,0001100000000000,0001100000000000,1010,0001100000000000,0000000000010000,1010,1001,--PQPQ----r/----A-tR|RS|TXYaXYbPQ;16;1
// Written guards by what PRF-201 follows (row `user-predicates`, O-43; D-1471 to D-1477,
// I-900): a `forEach` in a branch and in a loop, a flag by a flag, by a pattern and with a
// mark, a loop that steps its index in the condition, writes in a `finally`, a `catch` past
// the read of a member, a call that writes nothing, and two guards of a union with a write
// between: what each says of each sample is what the sample is, and a read narrowed by it
// runs.
type U = { k: "a"; readonly x: unknown; readonly y: unknown } | { k: "b"; readonly x: unknown; readonly y: unknown };
type X = { k: "a"; readonly x: string; readonly y: unknown } | { k: "b"; readonly x: string; readonly y: unknown };
type Y = { k: "a"; readonly x: unknown; readonly y: string } | { k: "b"; readonly x: unknown; readonly y: string };
type Both = { k: "a"; readonly x: string; readonly y: string } | { k: "b"; readonly x: string; readonly y: string };

const DEBUG = false;
const seen = new Set<string>();
const log: string[] = [];

function inBranch(v: unknown): v is string[] {
  let ok = true;
  if (Array.isArray(v)) {
    v.forEach((e) => { if (typeof e !== "string") ok = false; });
  } else {
    ok = false;
  }
  return ok;
}
function listed(v: unknown): v is string[] {
  const errors: string[] = [];
  if (!Array.isArray(v)) errors.push("no array");
  else v.forEach((e, i) => { if (typeof e !== "string") errors.push(`${i}`); });
  return errors.length === 0;
}
function inLoop(v: unknown): v is string[][] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const r of v) {
    if (!Array.isArray(r)) return false;
    r.forEach((e) => { if (typeof e !== "string") ok = false; });
  }
  return ok;
}
function byIndex(v: unknown[][]): v is string[][] {
  let ok = true;
  for (let i = 0; i < v.length; i++) {
    v[i].forEach((e) => { if (typeof e !== "string") ok = false; });
  }
  return ok;
}
function tagged(v: unknown): v is { tags?: string[] } {
  if (typeof v !== "object" || v === null) return false;
  let ok = true;
  if ("tags" in v && v.tags !== undefined) {
    if (!Array.isArray(v.tags)) return false;
    v.tags.forEach((t) => { if (typeof t !== "string") ok = false; });
  }
  return ok;
}
function byRow(v: unknown[][]): v is string[][] {
  let ok = true;
  v.forEach((r) => {
    let bad = false;
    r.forEach((e) => { if (typeof e !== "string") bad = true; });
    if (bad) ok = false;
  });
  return ok;
}
function byFlags(v: { a: unknown; b: unknown }): v is { a: string; b: string } {
  let bad = false;
  if (typeof v.a !== "string") bad = true;
  if (typeof v.b !== "string") bad = true;
  let ok = true;
  if (bad) ok = false;
  return ok;
}
function byPattern(v: unknown): v is string {
  let ok = false;
  if (typeof v === "string") [ok] = [true];
  if (!ok) ok = false;
  return ok;
}
function byMark(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let n = 0;
  for (const e of v) { if (typeof e !== "string") n!++; }
  return n === 0;
}
function whileDown(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let i = v.length;
  while (i--) { if (typeof v[i] !== "string") return false; }
  return true;
}
function forDown(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (let i = v.length; --i >= 0;) { if (typeof v[i] !== "string") return false; }
  return true;
}
function logged(v: { a: unknown; b: unknown }, w: { n: number }): v is { a: string; b: unknown } {
  let ok = false;
  try { ok = typeof v.a === "string"; } finally { w.n = 5; log.push("done"); }
  return ok;
}
function returned(v: unknown[]): v is string[] {
  try {
    for (const e of v) { if (typeof e !== "string") return false; }
  } finally {
    log.push("end");
  }
  return true;
}
function caught(v: unknown): v is { a: string } {
  try {
    return typeof v === "object" && v !== null && "a" in v && typeof v.a === "string";
  } catch {
    return false;
  }
}
function counted(v: { a: unknown; b: unknown }, w: { a: unknown }): v is { a: string; b: unknown } {
  if (typeof v.a !== "string") return false;
  if (DEBUG) { w.a = 2; }
  seen.add(v.a);
  for (w.a of ["y", "z"]) { log.push("w"); }
  return true;
}
function hasX(v: U): v is X { return typeof v.x === "string"; }
function hasY(v: U): v is Y { return typeof v.y === "string"; }
function hasBoth(v: U, w: { y: unknown }): v is Both {
  if (!hasX(v)) return false;
  w.y = 1;
  return hasY(v);
}

const samples: unknown[] = [
  "s", null, {}, [], ["p", "q"], ["p", 1], [1, "p"], [null], [["r"], []], [["r"], [2]], [[], "r"],
  { a: "a" }, { a: 1 }, { tags: ["t"] }, { tags: [1] }, { tags: 2 },
];
const rows: unknown[][][] = [[], [[]], [["r"], []], [["r"], [2]], [[2], ["r"]], [["r", 2]], [["r", "s"], ["t"]]];
const pairs: { a: unknown; b: unknown }[] = [{ a: "x", b: "y" }, { a: 1, b: "y" }, { a: "x", b: 1 }, { a: 1, b: 1 }];
const kinds: U[] = [
  { k: "a", x: "x", y: "y" }, { k: "b", x: 1, y: "y" }, { k: "b", x: "x", y: 1 }, { k: "b", x: "p", y: "q" },
];
function marks<T>(of: T[], is: (v: T) => boolean): string {
  return of.map((v) => (is(v) ? "1" : "0")).join("");
}
function reads(): string {
  let out = "";
  for (const v of samples) {
    if (inBranch(v)) out += v.map((e) => e.toUpperCase()).join("");
    if (whileDown(v)) out += v.join("").toUpperCase();
    if (inLoop(v)) out += v.map((r) => r.join("+")).join("/");
    if (tagged(v)) out += (v.tags ?? ["-"]).join("");
    if (caught(v)) out += v.a.toUpperCase();
  }
  for (const v of rows) { if (byRow(v)) out += v.map((r) => r.join("").toUpperCase()).join("|"); }
  for (const v of pairs) { if (byFlags(v)) out += v.a.toUpperCase() + v.b.toUpperCase(); }
  for (const v of kinds) { if (hasBoth(v, { y: 0 })) out += v.k + v.x.toUpperCase() + v.y.toUpperCase(); }
  return `${out};${log.length};${seen.size}`;
}

function main(): string {
  const w = { n: 0 };
  const any: { a: unknown } = { a: 0 };
  return [
    marks(samples, (v) => inBranch(v)), marks(samples, (v) => listed(v)), marks(samples, (v) => inLoop(v)),
    marks(rows, (v) => byIndex(v)), marks(samples, (v) => tagged(v)), marks(rows, (v) => byRow(v)),
    marks(pairs, (v) => byFlags(v)), marks(samples, (v) => byPattern(v)), marks(samples, (v) => byMark(v)),
    marks(samples, (v) => whileDown(v)), marks(samples, (v) => forDown(v)), marks(pairs, (v) => logged(v, w)),
    marks(samples, (v) => Array.isArray(v) && returned(v)), marks(samples, (v) => caught(v)),
    marks(pairs, (v) => counted(v, any)), marks(kinds, (v) => hasBoth(v, { y: 0 })), reads(),
  ].join(",");
}
