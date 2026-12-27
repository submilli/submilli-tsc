// result: 0
// A rest parameter of a tuple's type (INT-044, D-315): it holds the tuple
// of the arguments a call writes, as JavaScript passes them, so its
// length is the written count even where the tuple has optional elements
// (an array spread at an optional element, which would give it more, is
// row `spread-position-shift`'s error, PRF-007); a call spreads into it; of
// a function, a closure and a nested function.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function k(...args: [number, string?]): number {
  return args.length * 10 + args[0];
}
function p(...args: [number, string]): string {
  return args[1] + String(args[0]);
}
function lead(x: string, ...rest: [number, number]): string {
  return x + String(rest[0] + rest[1]) + String(rest.length);
}
function after(a: number, b: number = 9, ...r: [string?]): string {
  return String(a) + String(b) + String(r.length);
}
function main(): number {
  check(k(1) === 11, 1);
  check(k(1, "a") === 21, 2);
  check(k(1, undefined) === 21, 3);
  const t: [number, string?] = [3];
  check(k(...t) === 13, 4);
  const full: [number, string?] = [3, "b"];
  check(k(...full) === 23, 5);
  check(p(2, "b") === "b2", 6);
  check(lead("s", 1, 2) === "s32", 7);
  check(lead("s", ...[4, 5]) === "s92", 8);
  const q = (...args: [number, number]): number => args[0] - args[1];
  check(q(5, 2) === 3, 9);
  function inner(...args: [string, string?]): number {
    return args.length;
  }
  check(inner("a") === 1 && inner("a", "b") === 2, 10);
  // A tuple of no required element after a defaulted parameter: a call
  // may leave both out.
  check(after(1) === "190" && after(1, 2, "x") === "121", 11);
  return failed;
}
