// result: 0
// A `Uint8Array` element written past its length (INT-030): JavaScript
// ignores the write, as a typed array never grows.
function main(): number {
  const u = new Uint8Array(2);
  u[5] = 3;
  if (u.length !== 2) return 1;
  if (u[1] !== 0) return 2;
  return 0;
}
