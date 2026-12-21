// result: true
// A `delete` of `g.v` after `delete g.v` narrowed it to `undefined`, with
// a call between: the pin checks the second operand as a read of a
// narrowed path, but JavaScript removes the property without reading it,
// so no detector takes it for a read, and it runs as JavaScript (since
// PRF-025 the call ends the narrowing, row `path-narrowing-across-calls`).
type Box = { v?: number };
let g: Box = { v: 1 };
function touch(): void {
  g.v = 2;
}
function main(): string {
  delete g.v;
  touch();
  delete g.v;
  return String(!("v" in g));
}
