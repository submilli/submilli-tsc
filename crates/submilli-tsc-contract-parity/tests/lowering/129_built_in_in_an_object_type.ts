// result: 3
// A string is a value of the object type `{ length: number }`:
// TypeScript's types are structural, and JavaScript passes it. (Until
// `00c48549`, INT-041's re-pin, the back end moved it into the object
// type's slot by a cast that a string fails: SUB-2263, row
// `built-in-object-slot`.)
function size(of: { length: number }): number {
  return 3;
}
function main(): number {
  return size("abc");
}
