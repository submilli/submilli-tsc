// result: F2
// A number compared with an enum member is that member to TypeScript
// (INT-006): the read inside the check is narrowed from `number` to
// `E.B`. The back end at the pin emits a module that does not load for a
// narrowing between a number and a numeric enum (row
// `number-to-enum-narrowing`, SUB-2295): this script is in the ledger of
// upstream defects.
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
