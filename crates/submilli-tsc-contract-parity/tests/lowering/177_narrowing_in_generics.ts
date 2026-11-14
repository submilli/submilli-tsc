// result: 0
// Narrowing a value of a type parameter (INT-006): by `typeof`, by a
// comparison with `null`, of `T | null` and `T | undefined`, through
// `??`, and of a parameter whose bound is a union.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function describe<T>(x: T): string {
  if (typeof x === "string") {
    return x;
  }
  if (typeof x === "number") {
    return x > 0 ? "positive" : "other";
  }
  if (x === null) {
    return "null";
  }
  return "?";
}
function orElse<T>(x: T | null, fallback: T): T {
  if (x === null) {
    return fallback;
  }
  return x;
}
function firstDefined<T>(a: T | undefined, b: T): T {
  return a ?? b;
}
function present<T>(x: T | undefined): boolean {
  return x !== undefined;
}
function bound<T extends string | number>(x: T): number {
  if (typeof x === "string") {
    return x.length;
  }
  return 0;
}
function main(): number {
  check(describe("s") === "s", 1);
  check(describe(3) === "positive", 2);
  check(describe(-3) === "other", 3);
  check(describe(null) === "null", 4);
  check(describe(true) === "?", 5);
  check(orElse<number>(null, 4) === 4, 6);
  check(orElse(7, 4) === 7, 7);
  check(firstDefined<string>(undefined, "b") === "b", 8);
  check(firstDefined("a", "b") === "a", 9);
  check(present(1), 10);
  check(!present<number>(undefined), 11);
  check(bound("abc") === 3, 12);
  check(bound(5) === 0, 13);
  return failed;
}
