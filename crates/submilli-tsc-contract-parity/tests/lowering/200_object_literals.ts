// result: 0
// Object literals in canonical layout (INT-019): properties written out and
// in shorthand, read back by name; the values run in source order.
type Point = { x: number; y: number };
let log = 0;
function note(step: number, value: number): number {
  log = log * 10 + step;
  return value;
}
function logged(): number {
  return log;
}
function main(): number {
  const x = 3;
  const p = { x, y: 4 };
  if (p.x !== 3) return 1;
  if (p.y !== 4) return 2;
  const q: Point = { y: note(1, 1), x: note(2, 2) };
  if (q.x !== 2 || q.y !== 1) return 3;
  if (logged() !== 12) return 4;
  const r = { a: note(3, 1), b: "s", c: note(4, 5) };
  if (r.c !== 5 || r.b !== "s") return 5;
  if (logged() !== 1234) return 6;
  const nested = { inner: { v: true }, list: [1, 2] };
  if (!nested.inner.v) return 7;
  const empty = {};
  if (JSON.stringify(empty) !== "{}") return 8;
  return 0;
}
