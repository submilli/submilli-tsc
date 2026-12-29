// result: 0
// The copies that the rows of PRF-157 accept, and their repairs: a rest and a
// spread of what is a value's own, and what `Object.assign` writes.
class Q {
  x = 1;
  m(): number {
    return this.x;
  }
}
class E2 extends Error {
  code = 7;
}
class Own extends Error {
  override name = "Own";
  override message = "own";
}
class Field {
  x = 2;
  f = (): number => this.x;
}
interface Named {
  x: number;
  m(): number;
}
interface Held {
  x: number;
  f: () => number;
}
// The method is read by the pattern, so the rest has the fields alone.
function rested(v: Named): number {
  const { m, ...r } = v;
  return typeof m === "function" ? Object.keys(r).length : 0;
}
function restedKeys(v: Named): string {
  const { m, ...r } = v;
  return typeof m + ":" + String("m" in r) + ":" + String(r.x);
}
function failed(e: E2): string {
  const { name, message, ...r } = e;
  return `${name}|${message}|${r.code}`;
}
function listed(xs: number[]): number {
  const [first, ...r] = xs;
  return (first ?? 0) + r.length;
}
// An object literal's method is its own.
function made(): number {
  const t: { x: number; m(): number } = {
    x: 3,
    m() {
      return 4;
    },
  };
  const { x, ...r } = t;
  return x + r.m();
}
function spread(v: Held): number {
  const r = { ...v };
  return r.f() + r.x;
}
function main(): number {
  if (rested({ x: 1, m: () => 2 }) !== 1 || rested(new Q()) !== 1) return 1;
  if (restedKeys(new Q()) !== "function:false:1") return 2;
  if (failed(new E2("bad")) !== "Error|bad|7") return 3;
  if (listed([1, 2, 3]) !== 3 || made() !== 7) return 4;
  if (spread(new Field()) !== 4) return 5;
  const own = { ...new Own() };
  // (Not its `message`, which upstream's copy leaves out: I-326.)
  if (own.name !== "Own") return 6;
  return 0;
}
