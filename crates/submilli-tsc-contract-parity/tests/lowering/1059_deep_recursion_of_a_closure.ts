// result: 2000|100|RangeError
// A closure that calls itself 2,000 deep, and 100 deep through a method of
// the global scope (row `call-depth`, SUB-2430, I-226: the back end
// stopped with "call stack exhausted" until `e319ffe7`, INT-150's re-pin).
// A recursion with no end throws a `RangeError` a program catches, as
// JavaScript's engines do.
const r = (n: number): number => (n <= 0 ? 0 : 1 + r(n - 1));
const m = (n: number): number => (n <= 0 ? 0 : [n].map((k: number) => m(k - 1))[0] + 1);
const endless = (n: number): number => 1 + endless(n + 1);
function main(): string {
  let caught = "none";
  try {
    endless(0);
  } catch (e) {
    caught = e.name;
  }
  return [r(2000), m(100), caught].join("|");
}
