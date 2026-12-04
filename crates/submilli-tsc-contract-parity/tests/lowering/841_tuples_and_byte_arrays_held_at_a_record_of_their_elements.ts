// result: 0
// A tuple is a value of `{ 0: number }`: held beside byte arrays, it is
// told from the record's other objects by `Array.isArray` and written by
// index, as JavaScript writes it (INT-120 review, round 2).
function w(x: Uint8Array | { 0: number }): void { x[0] = 7; }
function v(x: Uint8Array | { 0: number }): number { return (x[0] = 9); }
function main(): number {
  const t: [number] = [5];
  w(t);
  assert(t[0] === 7, "the tuple's element written: " + t[0]);
  const b = new Uint8Array([1]);
  w(b);
  assert(b[0] === 7, "the byte written");
  const o = { 0: 1 };
  w(o);
  assert(o[0] === 7, "the object's member written");
  assert(v(t) === 9 && t[0] === 9, "the write as a value");
  return 0;
}
