// result: sssssssssssssssss|nnnnnnnnnnnnnnnnn|first a,at 4,closure ad,name da,other 1a2bc3d,copy d d 3,find b+c,search ad,search ,key m,cut a,cut abc,constant 1,constant 0,first a,at 4,closure ad,name da,other 1a2bc3d,copy d d 3,find b+c,search ad,search ,key m,cut a,cut abc,constant 1,constant 0
// Guards whose `catch` never runs, past a row that is told of where its function is called, by the
// length of another list, by an index that a closure, a name or a search gives, by what a method
// makes of a list, by a key that a `Map` is written with and past a length that is cut (row
// `guard-false-branch`; I-900, I-2486, I-2728, PRF-277).
type V = string | number;
function first(q: string[][]): string[] {
  return q[0]!;
}
function at(q: string[][], i: number): string[] {
  return q[i]!;
}
function byCall(v: V, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string";
  const r = first(xs);
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`first ${r.join("+")}`);
  return typeof v === "string";
}
function byIndexGiven(v: V, xs: string[][]): v is string {
  let i = 0;
  let n = 0;
  while (i < xs.length) {
    const r = at(xs, i++);
    try {
      n += r.length;
    } catch {
      return false;
    }
  }
  log.push(`at ${n}`);
  return typeof v === "string";
}
function byClosure(v: V, xs: string[][]): v is string {
  let i = 0;
  const next = (): void => {
    i += 2;
  };
  let text = "";
  while (i < xs.length) {
    const r = xs[i]!;
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.join("");
    next();
  }
  log.push(`closure ${text}`);
  return typeof v === "string";
}
function byName(v: V, xs: string[][]): v is string {
  let n = 1;
  let text = "";
  for (let i = xs.length - 1; i >= 0; i -= n) {
    const r = xs[i]!;
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.join("");
    n++;
  }
  log.push(`name ${text}`);
  return typeof v === "string";
}
function byOther(v: V, xs: number[], ys: string[][]): v is string {
  if (xs.length !== ys.length) return typeof v === "string";
  let text = "";
  for (let i = 0; i < xs.length; i++) {
    const r = ys[i]!;
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += `${xs[i]}${r.join("")}`;
  }
  log.push(`other ${text}`);
  return typeof v === "string";
}
function byCopy(v: V, xs: string[][]): v is string {
  if (xs.length === 0) return typeof v === "string";
  const last = xs.slice(-1).pop()!;
  const again = [...xs].reverse()[0]!;
  try {
    if (last.length === 0 || again.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`copy ${last.join("+")} ${again.join("+")} ${xs.length}`);
  return typeof v === "string";
}
function byFind(v: V, xs: string[][]): v is string {
  if (!xs.some((x) => x.length > 1)) return typeof v === "string";
  const r = xs.find((row) => row.length > 1)!;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`find ${r.join("+")}`);
  return typeof v === "string";
}
function bySearch(v: V, xs: string[][]): v is string {
  const i = xs.findIndex((x) => x.length > 1);
  if (i !== -1) xs[i] = xs.pop()!;
  let text = "";
  for (const r of xs) {
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.join("");
  }
  log.push(`search ${text}`);
  return typeof v === "string";
}
function byWrittenKey(v: V): v is string {
  const m = new Map<string, string[]>([["a", ["m"]]]);
  const r = m.get("a")!;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`key ${r.join("+")}`);
  return typeof v === "string";
}
function byCut(v: V, xs: string[][], n: number): v is string {
  if (n >= 0 && n < xs.length) xs.length = n;
  if (xs.length > 2) xs.length -= 1;
  let text = "";
  for (const r of xs) {
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.join("");
  }
  log.push(`cut ${text}`);
  return typeof v === "string";
}
const KINDS = ["a", "b"];
function byConstant(v: V, s: string): v is string {
  let n = 0;
  try {
    if (KINDS.includes(s)) n = s.split(",").length * 2 - 1;
  } catch {
    return false;
  }
  log.push(`constant ${n}`);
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
      byCall(v, rows()),
      byCall(v, []),
      byIndexGiven(v, rows()),
      byClosure(v, rows()),
      byName(v, rows()),
      byOther(v, [1, 2, 3], rows()),
      byOther(v, [1], rows()),
      byCopy(v, rows()),
      byFind(v, rows()),
      byFind(v, [["a"]]),
      bySearch(v, rows()),
      bySearch(v, []),
      byWrittenKey(v),
      byCut(v, rows(), 1),
      byCut(v, rows(), 7),
      byConstant(v, "a"),
      byConstant(v, "z"),
    ];
    out.push(told.map((is) => (is ? "s" : "n")).join(""));
  }
  return `${out.join("|")}|${log.join(",")}`;
}
