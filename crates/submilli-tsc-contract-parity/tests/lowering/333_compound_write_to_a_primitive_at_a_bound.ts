// throws: TypeError
// A compound assignment of a string's `length` through a type parameter
// whose bound is an object type a string is a value of (INT-034, D-234):
// JavaScript (a module, in strict mode) throws a `TypeError`, as the
// property is read-only. Until `00c48549` (SUB-2263, INT-041's re-pin)
// the back end stopped with `cast failure` at the write, row
// `built-in-object-slot`.
function f<T extends { length: number }>(o: T): number {
  o.length += 5;
  return o.length;
}
function main(): number {
  return f("abc");
}
