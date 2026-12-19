// throws: TypeError
// A write of a string's `length` through a type parameter whose bound is
// an object type a string is a value of (D-234): JavaScript (a module, in
// strict mode) throws a `TypeError`, as the property is read-only
// (INT-030, review round 9). Until `00c48549` (INT-041's re-pin) the
// back end stopped with `cast failure` where the string was written
// (SUB-2263, row `built-in-object-slot`). The string reaches the bound
// by a cast (PRF-020, D-933: O-22 rejects the implicit view; the cast
// keeps the run).
function f<T extends { length: number }>(o: T): number {
  o.length = 5;
  return o.length;
}
function main(): number {
  // (PRF-020, D-933: O-22 rejects the implicit view; the cast keeps the run)
  return f("abc" as unknown as { length: number });
}
