// throws: TypeError
// `delete` of an array's `length` through an object type that declares
// it optional (INT-035): an array's `length` cannot be removed, which
// strict-mode JavaScript reports as a `TypeError`.
function eraseLength(o: { length?: number }): boolean {
  return delete o.length;
}
function main(): number {
  eraseLength([1]);
  return 0;
}
