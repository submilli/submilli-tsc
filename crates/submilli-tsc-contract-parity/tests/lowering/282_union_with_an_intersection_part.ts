// result: 0
// A member of a union whose objects read it two ways, one through an
// intersection's built-in part, is read by name, as objects of two
// readings are (INT-031, review round 7). JavaScript reads the array's
// `length`; until `00c48549` (INT-041's re-pin) the back end stopped with
// `cast failure` on a built-in value read by name (SUB-2341, row
// `union-built-in-field`).
function f(x: (number[] & { e?: number }) | string[]): number { return x.length; }
function main(): number {
  // (PRF-020, D-933) declared at the intersection: a `number[]` value lacks
  // the optional member it would be held at.
  const xs: number[] & { e?: number } = [1, 2];
  return f(xs) === 2 ? 0 : 1;
}
