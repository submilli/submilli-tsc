// result: 0
// A byte array beside a string, which no test tells from the other
// objects: its element write stores the number of the value, a string's
// throws, as JavaScript does (INT-120 rust review, round 3).
function w(x: string | Uint8Array, i: number): void {
  // @ts-ignore
  x[i] = "7";
}
function v(x: string | Uint8Array, i: number, n: number | undefined): number | undefined {
  // @ts-ignore
  return (x[i] = n);
}
function main(): number {
  const b = new Uint8Array([1, 2]);
  w(b, 0);
  assert(b[0] === 7, "byte from string");
  assert(v(b, 1, undefined) === undefined && b[1] === 0, "undefined stored as 0");
  let threw = false;
  try { w("ab", 0); } catch (e) { threw = true; }
  assert(threw, "string write throws");
  return 0;
}
