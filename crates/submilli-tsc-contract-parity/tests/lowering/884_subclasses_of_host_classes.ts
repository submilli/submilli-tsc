// result: 0
// A class of the script extending a class of the global scope the host
// makes the objects of (INT-071, D-732): `Map`, `Set`, `RegExp`,
// `TextEncoder`; the inherited members, own fields and methods, the
// `super(…)` call, an override calling the base's method through `super`,
// `instanceof` of both classes, and the instance where the base's is
// expected.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Counter extends Map<string, number> {
  bumps = 0;
  bump(k: string): number {
    const n = (this.get(k) ?? 0) + 1;
    this.set(k, n);
    this.bumps = this.bumps + 1;
    return n;
  }
  override set(k: string, v: number): Map<string, number> {
    return super.set(k.toUpperCase(), v);
  }
}
class Tags extends Set<string> {
  constructor(first: string) {
    super([first]);
  }
  both(a: string): boolean {
    return this.has(a) && this.size > 0;
  }
}
class Word extends RegExp {
  constructor(w: string) {
    super("\\b" + w + "\\b", "g");
  }
  hits(s: string): number {
    return this.test(s) ? 1 : 0;
  }
}
class Enc extends TextEncoder {
  len(s: string): number {
    return this.encode(s).length;
  }
}
function size(m: Map<string, number>): number {
  return m.size;
}
function main(): number {
  const c = new Counter();
  c.bump("a");
  check(c.bump("a") === 1, 1);
  check(c.get("A") === 1, 2);
  check(c.size === 1, 3);
  check(size(c) === 1, 4);
  check(c instanceof Map, 5);
  check(c instanceof Counter, 6);
  check(c.bumps === 2, 7);
  const t = new Tags("x");
  check(t.both("x"), 8);
  check(!t.both("y"), 9);
  check(t instanceof Set, 10);
  const w = new Word("cat");
  check(w.hits("a cat") === 1, 11);
  check(w instanceof RegExp, 12);
  check(w.flags === "g", 13);
  check(new Enc().len("abc") === 3, 14);
  const m: Map<string, number> = c;
  check(m instanceof Counter, 15);
  const u: unknown = new Map<string, number>();
  check(!(u instanceof Counter), 16);
  let n = 0;
  for (const [k, v] of c) {
    n = n + v + k.length;
  }
  check(n === 2, 17);
  check(JSON.stringify([...t]) === '["x"]', 18);
  return failed;
}
