// result: F2
// A number compared with an enum member is that member to TypeScript
// (INT-006): the read inside the check is narrowed from `number` to
// `E.B`. Until `3f7ba121` the back end emitted a module that did not load
// for a narrowing between a number and a numeric enum (row
// `number-to-enum-narrowing`, SUB-2295), and this script was in the
// ledger of upstream defects.
enum E {
  A = 1,
  B,
}
function f(n: number): string {
  if (n === E.B) {
    return String(n);
  }
  return "F";
}
function main(): string {
  return f(1).concat(f(2));
}
