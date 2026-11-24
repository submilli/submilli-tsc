// throws: TypeError
// A checked cast of a value of another type (INT-023, the operator's
// O-40, row `checked-as`): the run time's test of the cast's type fails
// and throws a `TypeError`. JavaScript runs the cast as nothing and gives
// `undefined` (`"text".x`).
type Box = { x: number };
function read(u: unknown): number {
  return (u as Box).x;
}
function main(): number {
  return read("text");
}
