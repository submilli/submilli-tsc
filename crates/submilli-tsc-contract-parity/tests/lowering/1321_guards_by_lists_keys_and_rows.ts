// result: 3,no,3,no,3,no,3,no,3,no,3,no,3,no|xy,no,xy,no,xy,no,xy,no,xy,no,xy,no|ab,no,ab,no,ab,no|t,no,t,no|p,q,no,no|long,no,long,no
// Guards that go over an object's own members by a name of their list and by a
// `for`-`in`, over an array by a name declared before, past a mark, by a
// `forEach` in a `try` and past a `break`; past a member given what it holds; of
// a union told apart by `else if`; and past a row read within its array (rows
// `user-predicates`, `guard-false-branch`, `index-signature-by-values`; I-900,
// I-2246, I-2367, PRF-213).
type Texts = Record<string, string>;
function byValues(v: object): v is Texts {
  const values = Object.values(v);
  return values.every((e) => typeof e === "string");
}
function byValuesLoop(v: object): v is Texts {
  const values = Object.values(v);
  if (values.length === 0) return true;
  for (let i = 0; i < values.length; i++) {
    if (typeof values[i] !== "string") return false;
  }
  return true;
}
function byKeys(v: object): v is Texts {
  const texts = v as Record<string, unknown>;
  const keys = Object.keys(texts);
  return keys.every((k) => typeof texts[k] === "string");
}
function byPairs(v: object): v is Texts {
  let ok = true;
  const pairs = Object.entries(v);
  for (const [, e] of pairs) {
    if (typeof e !== "string") ok = false;
  }
  return ok;
}
function byForIn(v: object): v is Texts {
  const texts = v as Record<string, unknown>;
  for (const k in texts) {
    if (typeof texts[k] !== "string") return false;
  }
  return true;
}
function byBranch(v: object): v is Texts {
  if (!Object.values(v).every((e) => typeof e === "string")) return false;
  return true;
}
function byNameBefore(v: object): v is Texts {
  let e: unknown;
  for (e of Object.values(v)) {
    if (typeof e !== "string") return false;
  }
  return true;
}
function inTry(v: unknown[]): v is string[] {
  let ok = true;
  try {
    v.forEach((e) => {
      if (typeof e !== "string") ok = false;
    });
  } catch {
    return false;
  }
  return ok;
}
function inTryFinally(v: unknown[]): v is string[] {
  let ok = true;
  let n = 0;
  try {
    v.forEach((e) => {
      if (typeof e !== "string") ok = false;
    });
  } finally {
    n += 1;
  }
  return ok;
}
function byLoopName(v: unknown[]): v is string[] {
  let e: unknown;
  for (e of v) {
    if (typeof e !== "string") return false;
  }
  return true;
}
function byMark(v: unknown[]): v is string[] {
  let ok = true;
  v!.forEach((e) => {
    if (typeof e !== "string") ok = false;
  });
  return ok;
}
function byCast(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (const e of v as unknown[]) {
    if (typeof e !== "string") return false;
  }
  return true;
}
function byItself(v: unknown[]): v is string[] {
  let ok = true;
  for (const e of v) {
    if (typeof e !== "string") ok = false;
    ok = ok;
  }
  return ok;
}
function rowsPastABreak(v: unknown[][]): v is string[][] {
  let ok = true;
  for (const row of v) {
    if (!ok) break;
    row.forEach((e) => {
      if (typeof e !== "string") ok = false;
    });
  }
  return ok;
}
function rowsPastAContinue(v: unknown[][]): v is string[][] {
  let ok = true;
  for (const row of v) {
    if (row.length === 0) continue;
    row.forEach((e) => {
      if (typeof e !== "string") ok = false;
    });
  }
  return ok;
}
function rowsByIndex(v: unknown[][]): v is string[][] {
  for (let i = 0; i < v.length; i++) {
    for (const e of v[i]!) {
      if (typeof e !== "string") return false;
    }
  }
  return true;
}
type Held = { u: { t: unknown } };
function isHeld(v: Held, w: Held): v is { u: { t: string } } {
  const u = v.u;
  if (typeof u.t !== "string") return false;
  w.u = v.u;
  return true;
}
function isOneOrMore(v: unknown): v is string[] | string {
  let ok = true;
  if (Array.isArray(v)) {
    for (const e of v) {
      if (typeof e !== "string") ok = false;
    }
  } else if (typeof v !== "string") ok = false;
  return ok;
}
function pastRows(v: string | number, rows: string[][]): v is string {
  for (let i = 0; i < rows.length; i++) {
    const row = rows[i];
    try {
      if (row.length > 9) return typeof v === "string";
    } catch {
      return false;
    }
  }
  return typeof v === "string";
}
function pastARow(v: string | number, rows: string[][]): v is string {
  const row = rows[3];
  if (row === undefined) return typeof v === "string";
  try {
    if (row.every((e) => e === "")) return typeof v === "string";
  } catch {
    return false;
  }
  return typeof v === "string";
}
function main(): string {
  const right: object = { a: "x", b: "yz" };
  const wrong: object = { a: "x", b: 5 };
  const texts: string[] = [];
  for (const guard of [byValues, byValuesLoop, byKeys, byPairs, byForIn, byBranch, byNameBefore]) {
    texts.push(guard(right) ? String((right.a + right.b).length) : "no");
    texts.push(guard(wrong) ? "wrong" : "no");
  }
  const list: unknown[] = ["x", "y"];
  const mixed: unknown[] = ["x", 1, "y"];
  const lists: string[] = [];
  for (const guard of [inTry, inTryFinally, byLoopName, byMark, byCast, byItself]) {
    lists.push(guard(list) ? list.join("") : "no");
    lists.push(guard(mixed) ? "wrong" : "no");
  }
  const rows: unknown[][] = [["a"], [], ["b"]];
  const mixedRows: unknown[][] = [["a", 1], [], ["b"]];
  const all: string[] = [];
  for (const guard of [rowsPastABreak, rowsPastAContinue, rowsByIndex]) {
    all.push(guard(rows) ? rows.map((row) => row.join("")).join("") : "no");
    all.push(guard(mixedRows) ? "wrong" : "no");
  }
  const held: Held = { u: { t: "t" } };
  const other: Held = { u: { t: 1 } };
  const members: string[] = [];
  members.push(isHeld(held, held) ? held.u.t : "no");
  members.push(isHeld(other, other) ? "wrong" : "no");
  members.push(isHeld(held, other) ? held.u.t : "no");
  members.push(isHeld({ u: { t: 1 } }, held) ? "wrong" : "no");
  const kinds: string[] = [];
  for (const one of [["p"], "q", [1], 1] as unknown[]) {
    kinds.push(isOneOrMore(one) ? (typeof one === "string" ? one : one.join("")) : "no");
  }
  const past: string[] = [];
  const grid = [["a"], ["b"], [], [""]];
  for (const guard of [pastRows, pastARow]) {
    for (const one of ["long", 1] as (string | number)[]) {
      past.push(guard(one, grid) ? one : "no");
    }
  }
  return [texts, lists, all, members, kinds, past].map((part) => part.join(",")).join("|");
}
