// result: 0
// A member of a union whose objects read it two ways, one through an
// intersection's built-in part, is read by name, as objects of two
// readings are (INT-031, review round 7). JavaScript reads the array's
// `length`; the back end at the pin stops with `cast failure` on a
// built-in value read by name (SUB-2341, in the ledger).
function f(x: (number[] & { e?: number }) | string[]): number { return x.length; }
function main(): number {
  const xs: number[] = [1, 2];
  return f(xs) === 2 ? 0 : 1;
}
