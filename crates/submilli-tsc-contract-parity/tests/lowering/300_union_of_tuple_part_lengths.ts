// result: 0
// The `length` of a union whose members are intersections with tuple parts
// of different arities (INT-033's review, round 2): each member's tuple
// part reads `Array`'s `length` through its own view, so the objects read
// it in two ways and the union reads it by name (D-248). Until `00c48549`
// (INT-041's re-pin) the back end stopped at a by-name read of a built-in
// value (SUB-2341, row `union-built-in-field`).
function f(t: ([number] & { e?: number }) | ([number, number] & { f?: number })): number {
  return t.length;
}
function g(t: (number[] & { e?: number }) | ([number] & { f?: number })): number {
  return t.length;
}
function main(): number {
  if (f([1]) !== 1 || f([1, 2]) !== 2) return 1;
  if (g([1, 2, 3]) !== 3 || g([1]) !== 1) return 2;
  return 0;
}
