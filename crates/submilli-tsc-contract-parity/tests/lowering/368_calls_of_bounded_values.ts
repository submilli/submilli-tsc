// result: 0
// A call of a value of a type parameter whose bound is a function type
// (INT-042): the value viewed through its bound, then called; a bound that
// is a union of function types through its union signature too.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function apply<F extends (x: number) => number>(f: F, n: number): number {
  return f(n);
}
function either<F extends ((x: number) => number) | ((x: number) => string)>(f: F): string {
  return String(f(4));
}
function twice<F extends (s: string) => string>(f: F): string {
  return f(f("a"));
}
function nested<G extends (x: number) => number, F extends (g: G) => number>(f: F, g: G): number {
  return f(g);
}
function mixed<G extends StringConstructor | ((s: string) => string)>(g: G): string {
  return g("x");
}
function made<F extends ((s: string) => number) | ((s: string) => string)>(g: () => F): string {
  return String(g()("x"));
}
function madeMixed<F extends StringConstructor | ((s: string) => string)>(g: () => F): string {
  return g()("y");
}
function field<F extends (x: number) => number>(o: { g: F }): number {
  return o.g(3);
}
function main(): number {
  check(apply((x: number) => x + 1, 4) === 5, 1);
  check(apply((x: number) => x * x, 3) === 9, 2);
  check(either((x: number) => x + 1) === "5", 3);
  check(either((x: number) => "s" + x) === "s4", 4);
  check(twice((s: string) => s + "b") === "abb", 5);
  check(nested((g: (x: number) => number) => g(2), (x: number) => x * 10) === 20, 6);
  check(mixed(String) === "x" && mixed((s: string) => s + "!") === "x!", 7);
  check(made(() => (s: string) => s + "!") === "x!" && made(() => (s: string) => s.length) === "1", 8);
  check(madeMixed(() => String) === "y" && madeMixed(() => (s: string) => s + "?") === "y?", 9);
  check(field({ g: (x: number) => x * 2 }) === 6, 10);
  return failed;
}
