// result: ssssssssssss|nnnnnnnnnnnn|sibling none,sibling 1,chain end,cast a,loop 3,filter abc,satisfies none,generic a,order d,caller a b,copy 4 0,sibling none,sibling 1,chain end,cast a,loop 3,filter abc,satisfies none,generic a,order d,caller a b,copy 4 0
// Guards whose `catch` never runs, past a test for what a sibling type, a chain that ends early, a
// cast of the whole, `satisfies`, a function of the caller's and a list put in
// another order leave missing (row `guard-false-branch`; I-2727, PRF-278).
type V = string | number;
interface Shown {
  r?: string[];
  b: number;
}
interface Hidden {
  r?: string[];
  a: number;
}
class Both {
  r?: string[] = ["both"];
  a = 1;
  b = 2;
}
function bySibling(log: string[], v: V, o: Shown, p: Hidden): v is string {
  if (o.r === undefined) return typeof v === "string";
  p.r = undefined;
  const r = (o as { r?: string[] }).r;
  if (r === undefined) {
    log.push("sibling none");
    return typeof v === "string";
  }
  let n = 0;
  try {
    n = r.length;
  } catch {
    return false;
  }
  log.push(`sibling ${n}`);
  return typeof v === "string";
}
function byChain(log: string[], v: V, xs: { r: string[] }[]): v is string {
  const r = xs[5]?.r ?? ["end"];
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`chain ${r.join("+")}`);
  return typeof v === "string";
}
function byCast(log: string[], v: V, o: { r?: string[] }): v is string {
  if (o.r === undefined) return typeof v === "string";
  const r = (o as { r: string[] }).r;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`cast ${r.join("+")}`);
  return typeof v === "string";
}
function byLoopOfCast(log: string[], v: V, xs: (string[] | undefined)[]): v is string {
  let n = 0;
  for (const r of xs as string[][]) {
    if (r === undefined) continue;
    try {
      n += r.length;
    } catch {
      return false;
    }
  }
  log.push(`loop ${n}`);
  return typeof v === "string";
}
function byFilter(log: string[], v: V, xs: (string[] | null)[]): v is string {
  let text = "";
  for (const r of xs.filter((y) => y !== null) as string[][]) {
    try {
      if (r.length === 0) continue;
    } catch {
      return false;
    }
    text += r.join("");
  }
  log.push(`filter ${text}`);
  return typeof v === "string";
}
function bySatisfies(log: string[], v: V, o: { r: string[] }, xs: string[][]): v is string {
  (o.r satisfies string[]) = xs[5] ?? ["none"];
  const r = o.r;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`satisfies ${r.join("+")}`);
  return typeof v === "string";
}
function same<T>(x: T): T {
  return x;
}
function byGeneric(log: string[], v: V, o: { r: string[] }): v is string {
  const r = same(o.r);
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`generic ${r.join("+")}`);
  return typeof v === "string";
}
function byCaller(log: string[], v: V, o: { r: string[] }, h: () => void): v is string {
  const before = o.r;
  h();
  const r = o.r;
  if (r === undefined || r === null) return typeof v === "string";
  try {
    if (r.length + before.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`caller ${before.join("+")} ${r.join("+")}`);
  return typeof v === "string";
}
function byCopy(log: string[], v: V, xs: string[][], h: () => void): v is string {
  let n = 0;
  for (const r of xs.slice()) {
    h();
    try {
      n += r.length;
    } catch {
      return false;
    }
  }
  log.push(`copy ${n} ${xs.length}`);
  return typeof v === "string";
}
function byOrder(log: string[], v: V, xs: string[][]): v is string {
  if (xs.length === 0) return typeof v === "string";
  xs.reverse();
  const r = xs[0]!;
  try {
    if (r.length === 0) return typeof v === "string";
  } catch {
    return false;
  }
  log.push(`order ${r.join("+")}`);
  return typeof v === "string";
}
function rows(): string[][] {
  return [["a"], ["b", "c"], ["d"]];
}
function main(): string {
  const log: string[] = [];
  const out: string[] = [];
  const given: V[] = ["s", 1];
  for (const v of given) {
    const both = new Both();
    const told: boolean[] = [
      bySibling(log, v, both, both),
      bySibling(log, v, new Both(), both),
      byChain(log, v, []),
      byCast(log, v, { r: ["a"] }),
      byCast(log, v, {}),
      byLoopOfCast(log, v, [["a"], ["b", "c"]]),
      byFilter(log, v, [["a"], null, ["b", "c"]]),
      bySatisfies(log, v, { r: [] }, rows()),
      byGeneric(log, v, { r: ["a"] }),
      byOrder(log, v, rows()),
    ];
    const o = { r: ["a"] };
    told.push(
      byCaller(log, v, o, () => {
        o.r = ["b"];
      }),
    );
    const xs = rows();
    told.push(
      byCopy(log, v, xs, () => {
        xs.pop();
      }),
    );
    out.push(told.map((is) => (is ? "s" : "n")).join(""));
  }
  return `${out.join("|")}|${log.join(",")}`;
}
