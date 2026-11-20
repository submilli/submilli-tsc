// throws: TypeError
// `delete` of a string's `length` through an object type that declares
// it optional (INT-035): a string's `length` cannot be removed, which
// strict-mode JavaScript reports as a `TypeError`.
function eraseLength(o: { length?: number }): boolean {
  return delete o.length;
}
function main(): number {
  eraseLength("abc");
  return 0;
}
