// result: 0
// A built-in value at a type parameter whose bound is an object type
// (`T extends { length: number }` holding an array): the objects' group
// reads `length` by name, as of any object (INT-030). Until `00c48549`
// (INT-041's re-pin) the back end trapped at the read (SUB-2341, row
// `union-built-in-field`).
function g<T extends { length: number }>(t: T): number {
  return t.length;
}
function main(): number {
  if (g([1, 2]) !== 2) return 1;
  return 0;
}
