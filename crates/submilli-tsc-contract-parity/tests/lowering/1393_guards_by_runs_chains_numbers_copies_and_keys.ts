// result: ssssssssssssssss|nnnnnnnnnnnnnnnn|exported a a,method abcd,chain 1a2bc3d,number abcd,copy d a a 2,copy z z z 0,filter b+c,pattern abcdxy,pattern xy,key l 1,key m+n 2,exported a a,method abcd,chain 1a2bc3d,number abcd,copy d a a 2,copy z z z 0,filter b+c,pattern abcdxy,pattern xy,key l 1,key m+n 2
// Guards whose `catch` never runs, past a row that an exported function, a method or a function that
// calls itself gives, by a chain of lengths, by a number of the caller's, beside a copy that is popped,
// by a `filter` past a `some`, past rows that one pattern writes and by a key of a union
// (row `guard-false-branch`; I-2486, I-2728, PRF-293).
type V = string | number;
export function first(q: string[][]): string[] {
  return q[0]!;
}
function again(q: string[][], n: number): string[] {
  if (n > 0) return again(q, n - 1);
  return q[0]!;
}
class Table {
  row(q: string[][], i: number): string[] {
    return q[i]!;
  }
}
function byExported(v: V, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string";
  const r = first(xs);
  const s = again(xs, 3);
  try {
    if (r.length === 0 || s.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`exported ${r.join("+")} ${s.join("+")}`);
  return typeof v === "string";
}
function byMethod(v: V, t: Table, xs: string[][]): v is string {
  let text = "";
  for (let i = 0; i < xs.length; i++) {
    const r = t.row(xs, i);
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.join("");
  }
  log.push(`method ${text}`);
  return typeof v === "string";
}
function byChain(v: V, xs: number[], ys: string[][], zs: string[][]): v is string {
  if (xs.length !== ys.length || ys.length !== zs.length) return typeof v === "string";
  let text = "";
  for (let i = 0; i < xs.length; i++) {
    const r = zs[i]!;
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += `${xs[i]}${r.join("")}`;
  }
  log.push(`chain ${text}`);
  return typeof v === "string";
}
function byNumber(v: V, xs: string[][], n: number): v is string {
  if (xs.length !== n) return typeof v === "string";
  let text = "";
  for (let i = 0; i < n; i++) {
    const r = xs[i]!;
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.join("");
  }
  log.push(`number ${text}`);
  return typeof v === "string";
}
function byCopy(v: V, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string";
  const c = xs.slice();
  const last = c.pop();
  const r = xs[0]!;
  const s = c.concat(xs)[0]!;
  try {
    if (r.length === 0 || s.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`copy ${last?.join("+")} ${r.join("+")} ${s.join("+")} ${c.length}`);
  return typeof v === "string";
}
function byFilter(v: V, xs: string[][]): v is string {
  if (!xs.some((x) => x.length > 1)) return typeof v === "string";
  const r = xs.filter((x) => x.length > 1)[0]!;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`filter ${r.join("+")}`);
  return typeof v === "string";
}
function byPattern(v: V, xs: string[][]): v is string {
  const n = xs.length;
  [xs[n], xs[n + 1]] = [["x"], ["y"]];
  let text = "";
  for (const r of xs) {
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.join("");
  }
  log.push(`pattern ${text}`);
  return typeof v === "string";
}
class Pair {
  a: string[] = ["l"];
  b: string[] = ["m", "n"];
  k: "a" | "b" = "a";
  get held(): string[] {
    return this[this.k];
  }
}
function byKey(v: V, p: Pair, k: "a" | "b"): v is string {
  p.k = k;
  const r = p.held;
  const s = p[k];
  try {
    if (r.length === 0 || s.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`key ${r.join("+")} ${s.length}`);
  return typeof v === "string";
}
const log: string[] = [];
function rows(): string[][] {
  return [["a"], ["b", "c"], ["d"]];
}
function main(): string {
  const out: string[] = [];
  const given: V[] = ["s", 1];
  for (const v of given) {
    const told: boolean[] = [
      byExported(v, rows()),
      byExported(v, []),
      byMethod(v, new Table(), rows()),
      byChain(v, [1, 2, 3], rows(), rows()),
      byChain(v, [1], rows(), rows()),
      byNumber(v, rows(), 3),
      byNumber(v, rows(), 1.5),
      byNumber(v, rows(), NaN),
      byCopy(v, rows()),
      byCopy(v, [["z"]]),
      byFilter(v, rows()),
      byFilter(v, [["a"]]),
      byPattern(v, rows()),
      byPattern(v, []),
      byKey(v, new Pair(), "a"),
      byKey(v, new Pair(), "b"),
    ];
    out.push(told.map((is) => (is ? "s" : "n")).join(""));
  }
  return `${out.join("|")}|${log.join(",")}`;
}
