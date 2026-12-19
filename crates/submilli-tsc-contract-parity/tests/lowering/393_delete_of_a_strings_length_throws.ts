// throws: TypeError
// `delete` of a string's `length` through an object type that declares
// it optional (INT-035): a string's `length` cannot be removed, which
// strict-mode JavaScript reports as a `TypeError`. The string reaches the
// object type by a cast (PRF-020, D-933: O-22 rejects the implicit view;
// the cast keeps the run).
function eraseLength(o: { length?: number }): boolean {
  return delete o.length;
}
function main(): number {
  // (PRF-020, D-933: O-22 rejects the implicit view; the cast keeps the run)
  eraseLength("abc" as unknown as { length?: number });
  return 0;
}
