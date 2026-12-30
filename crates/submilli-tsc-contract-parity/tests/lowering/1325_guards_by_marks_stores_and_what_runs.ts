// result: ssssssssssssssss|nnnnnnnnnnnnnnnn|b+c,m+n,end 5,getter 1 2 4,set 4,held,itself b+c,reduce d,later 1,own 2,pattern w,half b+c,counts 12dbca,map 3,b+c,m+n,end 5,getter 1 2 4,set 4,put,itself b+c,reduce d,later 1,own 2,pattern w,half b+c,counts 12dbca,map 3
// Guards whose `catch` never runs, past a row that a mark, a key, a store, a getter, a setter,
// an iterable, a module, a call of itself, a callback or a pattern gives, and past an index
// that a `switch`, a name, a half, a lesser or a reversed count tells (row
// `guard-false-branch`; I-2486, I-2516 to I-2528, PRF-249).
type V = string | number;
type Box = { r: string[]; s: string[] };
function byMark(v: V, xs: string[][]): v is string {
  if (xs.length > 1) {
    xs.shift();
    const r = xs.shift()!;
    try {
      if (r.length > 9) return typeof v === "string";
    } catch {
      return false;
    }
    log.push(r.join("+"));
  }
  return typeof v === "string";
}
function byKey(v: V, m: Map<string, string[]>, k: string): v is string {
  if (!m.has(k)) return typeof v === "string";
  const r = m.get(k)!;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(r.join("+"));
  return typeof v === "string";
}
function byEnd(v: V, xs: string[][]): v is string {
  xs[xs.length] = ["end"];
  let n = 0;
  for (const r of xs) {
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    n += r.length;
  }
  log.push(`end ${n}`);
  return typeof v === "string";
}
class Counter {
  xs: string[][] = [["x"], ["y", "z"]];
  n = 0;
  get size(): number {
    this.n++;
    return this.xs.length;
  }
  set step(z: number) {
    this.n += z;
  }
}
function byGetter(v: V, c: Counter): v is string {
  if (c.xs.length < 1) return typeof v === "string";
  const n = c.size;
  c.step = 3;
  const r = c.xs[0]!;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`getter ${r.length} ${n} ${c.n}`);
  return typeof v === "string";
}
function bySet(v: V, xs: string[][], h: Set<number>): v is string {
  if (xs.length < 1) return typeof v === "string";
  let sum = 0;
  for (const n of h) sum += n;
  const r = xs[0]!;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`set ${r.length + sum}`);
  return typeof v === "string";
}
const held: Box = { r: ["held"], s: [] };
function put(xs: string[][]): void {
  held.r = xs[5] ?? ["put"];
}
function byModule(v: V): v is string {
  const { r } = held;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(r.join("+"));
  return typeof v === "string";
}
function byItself(v: V, xs: string[][], r: string[], d: number): v is string {
  if (d > 0) return byItself(v, xs, xs[d] ?? ["none"], d - 1);
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`itself ${r.join("+")}`);
  return typeof v === "string";
}
function byReduce(v: V, xs: string[][]): v is string {
  const r = xs.reduce((a, _, i) => xs[i + 1] ?? a, ["a"]);
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`reduce ${r.join("+")}`);
  return typeof v === "string";
}
function byLaterStore(v: V, xs: string[][], o: Box): v is string {
  const r = o.r;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`later ${r.length}`);
  o.r = xs[0] ?? ["other"];
  const own: Box = { r: ["a", "b"], s: [] };
  o.s = own.r;
  const mine = own.r;
  try {
    if (mine.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`own ${mine.length}`);
  return typeof v === "string";
}
function byPattern(v: V, o: { w: Box }): v is string {
  o.w = { r: ["w"], s: [] };
  const {
    w: { r },
  } = o;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`pattern ${r.join("+")}`);
  return typeof v === "string";
}
function bySwitch(v: V, xs: string[][]): v is string {
  switch (xs.length) {
    case 0:
      return typeof v === "string";
  }
  const isEmpty = xs.length === 0;
  if (isEmpty) return typeof v === "string";
  const half = xs[Math.floor(xs.length / 2)]!;
  try {
    if (half.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`half ${half.join("+")}`);
  return typeof v === "string";
}
function byCounts(v: V, xs: string[][]): v is string {
  let text = "";
  for (let i = 0; i < Math.min(xs.length, 2); i++) {
    const r = xs[i]!;
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.length;
  }
  const n = xs.length;
  for (let i = 0; i < n; i++) {
    const r = xs[n - 1 - i]!;
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    text += r.join("");
  }
  log.push(`counts ${text}`);
  return typeof v === "string";
}
function byMapValues(v: V, xs: string[][]): v is string {
  const m = new Map<string, string[]>([["a", ["b"]]]);
  m.set("c", xs[7] ?? ["d", "e"]);
  let n = 0;
  for (const [, r] of m) {
    try {
      if (r.length === 0) return typeof v === "string";
    } catch {
      return false;
    }
    n += r.length;
  }
  log.push(`map ${n}`);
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
      byMark(v, rows()),
      byMark(v, []),
      byKey(v, new Map([["k", ["m", "n"]]]), "k"),
      byKey(v, new Map(), "k"),
      byEnd(v, rows()),
      byGetter(v, new Counter()),
      bySet(v, rows(), new Set([1, 2])),
      byModule(v),
      byItself(v, rows(), ["r"], 2),
      byReduce(v, rows()),
      byLaterStore(v, rows(), { r: ["q"], s: [] }),
      byPattern(v, { w: { r: [], s: [] } }),
      bySwitch(v, rows()),
      bySwitch(v, []),
      byCounts(v, rows()),
      byMapValues(v, rows()),
    ];
    put([]);
    out.push(told.map((is) => (is ? "s" : "n")).join(""));
  }
  return `${out.join("|")}|${log.join(",")}`;
}
