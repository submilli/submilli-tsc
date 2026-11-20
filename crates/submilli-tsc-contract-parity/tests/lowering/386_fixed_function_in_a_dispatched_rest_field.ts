// result: 0
// A dispatched call of a field that holds a union of function types, one
// of them of a rest parameter: the objects' function is called through the
// union's signature (INT-042), whose rest parameter packs the arguments
// (INT-037), and JavaScript gives a function of fixed parameters its
// arguments one by one.
type A = { f: (x: number, y?: number) => number };
type B = { f: (x: number, ...r: number[]) => number };
function call(v: A | B): number {
  return v.f(1);
}
function main(): number {
  const a: A = { f: (x, y) => (y === undefined ? 0 : 1) };
  return call(a);
}
