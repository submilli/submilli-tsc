// result: 0
// `Date.UTC` held as a function value and called with arguments left out
// (INT-155): the call through a function type passes `undefined` for each,
// keeping the written ones in `authored_arguments`, as every such call
// does (INT-037, I-221), and JavaScript calls the function with the written
// ones alone, which `Date.UTC` tells from an `undefined`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function apply(f: (year: number, month?: number) => number): number {
  return f(2026);
}
function main(): number {
  const held = Date.UTC;
  check(held(2026) === 1767225600000, 1);
  check(held(2026, 1, 2) === 1769990400000, 2);
  check(apply(Date.UTC) === 1767225600000, 3);
  check(Number.isNaN(held(2026, undefined)), 4);
  return failed;
}
