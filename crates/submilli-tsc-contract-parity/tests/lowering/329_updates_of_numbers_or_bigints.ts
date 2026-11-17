// result: 0
// An update of a value that may be a number or a bigint (INT-034, I-189):
// JavaScript adds the one of the value's kind, which only the run time
// knows; of a local, a global and a field, prefix and postfix.
type O = { v: number | bigint };
let g: number | bigint = 2n;
function main(): number {
  let x: number | bigint = 1;
  x++;
  if (x !== 2) return 1;
  let y: number | bigint = 5n;
  const old = y++;
  if (old !== 5n || y !== 6n) return 2;
  const n = ++y;
  if (n !== 7n) return 3;
  --x;
  if (x !== 1) return 4;
  g--;
  if (g !== 1n) return 5;
  const o: O = { v: 3n };
  o.v--;
  const p = o.v++;
  if (p !== 2n || o.v !== 3n) return 6;
  o.v = 1.5;
  const q = ++o.v;
  if (q !== 2.5) return 7;
  return 0;
}
