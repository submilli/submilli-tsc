// result: 0
// `Object`'s member of a union of interfaces whose members take other
// arguments than `Object`'s (`u.toString("q")` of a `T1 | R1`, INT-096,
// I-470) is the read by name of the property JavaScript reads and its call:
// an object of no own member reads `Object.prototype`'s, which ignores the
// argument. Upstream's back end finds no inherited member by name
// (SUB-2526, in the ledger).
interface T1 {
  toString(x?: string): string;
}
interface R1 {
  toString(radix?: string): string;
  r: 1;
}
function byName(u: T1 | R1): string {
  return u.toString("q");
}
function main(): number {
  const plain: T1 = {};
  return byName(plain) === "[object Object]" ? 0 : 1;
}
