// result: 0
// The optional, defaulted and rest parameters of arrow functions,
// function expressions and nested functions (INT-037): an expression
// body with a default runs the default first and returns its value.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  const add = (a: number, b: number = 10): number => a + b;
  const opt = function (a: string, b?: string): string {
    return b === undefined ? a : a + b;
  };
  function nested(x: number, y = x * 2): number {
    return x + y;
  }
  let seen = 0;
  const counted = (n = ++seen): number => n;
  const outer = 5;
  const reach = (k = outer + 1): number => k;
  check(add(1) === 11, 1);
  check(add(1, 2) === 3, 2);
  check(add(1, undefined) === 11, 3);
  check(opt("a") === "a" && opt("a", "b") === "ab", 4);
  check(nested(2) === 6 && nested(2, 1) === 3, 5);
  check(counted() === 1 && counted() === 2 && counted(9) === 9 && seen === 2, 6);
  check(reach() === 6 && reach(1) === 1, 7);
  check(((x = 2): number => x * x)() === 4, 8);
  const later = (f = (): number => v, v = 3): number => f();
  check(later() === 3 && later(undefined, 4) === 4, 9);
  // A parameter past an immediate call's arguments is optional
  // (`isOptionalParameter`).
  check(((a: number, b) => a + (b === undefined ? 1 : 2))(1) === 2, 10);
  check(((a, b) => typeof a + typeof b)() === "undefinedundefined", 11);
  return failed;
}
