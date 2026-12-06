// result: 0
// `super` in a subclass of a class the host makes the objects of
// (INT-071, D-732): the base's method called through `super` in an
// override (`Map`'s `set`, `RegExp`'s `test`), its accessor read through
// `super` (`Map`'s `size`), reached through the base's type too, and a
// constructor that passes arguments on.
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
  bumps: number = 0;
  set(k: string, v: number): Map<string, number> {
    this.bumps = this.bumps + 1;
    return super.set(k.toUpperCase(), v);
  }
  get size(): number {
    return super.size + 100;
  }
  has(k: string): boolean {
    return super.has(k) || super["has"](k.toUpperCase());
  }
  clear(): void {
    super.clear();
    this.bumps = 0;
  }
}
class Tags extends Set<string> {
  first: string;
  constructor(first: string) {
    super([first]);
    this.first = first;
  }
  add(v: string): Set<string> {
    return super.add(v + "!");
  }
  get size(): number {
    return super.size * 2;
  }
}
class Word extends RegExp {
  constructor(w: string) {
    super("\\b" + w + "\\b", "g");
  }
  hits(s: string): number {
    return this.test(s) ? 1 : 0;
  }
  test(s: string): boolean {
    return super.test(s + " cat");
  }
  get source(): string {
    return "<" + super.source + ">";
  }
}
class Enc extends TextEncoder {
  encode(s: string): Uint8Array {
    return super.encode(s + "!");
  }
}
function main(): number {
  const c = new Counter();
  c.set("a", 4);
  const m: Map<string, number> = c;
  m.set("b", 5);
  check(c.size === 102, 1);
  check(m.size === 102, 2);
  check(c.bumps === 2, 3);
  check(c.get("A") === 4, 4);
  check(c.has("b"), 5);
  check(!c.has("z"), 6);
  c.clear();
  check(c.size === 100 && c.bumps === 0, 7);
  const t = new Tags("x");
  // (JavaScript's `Set` constructor adds each element by the instance's
  // `add`, the override.)
  check(!t.has("x") && t.has("x!") && t.first === "x", 8);
  t.add("y");
  check(t.has("y!") && !t.has("y"), 9);
  check(t.size === 4, 10);
  const s: Set<string> = t;
  s.add("z");
  check(s.has("z!") && s.size === 6, 11);
  const w = new Word("cat");
  check(w.hits("dog") === 1, 12);
  check(w.flags === "g", 13);
  check(w.source === "<\\bcat\\b>", 14);
  const r: RegExp = w;
  check(r.source === "<\\bcat\\b>", 15);
  check(new Enc().encode("ab").length === 3, 16);
  const e: TextEncoder = new Enc();
  check(e.encode("").length === 1, 17);
  return failed;
}
