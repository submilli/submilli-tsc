// result: 0
// Methods (INT-039): an object literal's method is a property that holds
// its closure, called through the literal's own type, an interface the
// script declares and an argument's parameter; its parameters take every
// form a closure's do, and it captures the locals around it. Names of
// strings and numbers too; a later member of a name replaces it.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Visitor {
  visit(n: number): number;
  name(): string;
}
function run(v: Visitor, n: number): number {
  return v.visit(n);
}
function make(base: number): Visitor {
  return {
    visit(n) {
      return n + base;
    },
    name() {
      return "made";
    },
  };
}
function main(): number {
  let calls = 0;
  const o = {
    x: 2,
    m(y: number): number {
      calls = calls + 1;
      return y * 10;
    },
    opt(a: number, b?: number, c: number = 3, ...rest: number[]): number {
      return a + (b ?? 0) + c + rest.length;
    },
    "a b"(): string {
      return "spaced";
    },
    7(): number {
      return 7;
    },
  };
  check(o.m(o.x) === 20 && calls === 1, 1);
  check(o.opt(1) === 4 && o.opt(1, 2, 0, 9, 9) === 5, 2);
  check(o["a b"]() === "spaced" && o[7]() === 7, 3);
  check(run({ visit(n) { return n * 2; }, name() { return "lit"; } }, 4) === 8, 4);
  const made = make(5);
  check(made.visit(1) === 6 && made.name() === "made", 5);
  const inner = {
    k(): number {
      const g = (z: number): number => z + calls;
      function h(): number {
        return 100;
      }
      return g(1) + h();
    },
  };
  check(inner.k() === 102, 6);
  const replaced = {
    f(): number {
      return 1;
    },
    ...{ g: 2 },
  };
  check(replaced.f() === 1 && replaced.g === 2, 7);
  // (A method is an own, enumerable property; the order of the keys is
  // row `sorted-keys`'s.)
  const keys = Object.keys(o);
  check(keys.length === 5 && keys.includes("m") && keys.includes("a b") && keys.includes("7"), 8);
  check(JSON.stringify({ k: 1, f(): number { return 1; } }) === '{"k":1}', 9);
  return failed;
}
