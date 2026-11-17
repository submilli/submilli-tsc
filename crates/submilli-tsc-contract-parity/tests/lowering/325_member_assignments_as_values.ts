// result: 0
// An assignment of a property or an element used as a value (INT-034):
// the value held, written, then read back; chains of them; in a loop's
// condition.
type O = { p: number; q: number; s?: string };
let n = 0;
function next(): number { n += 1; return n < 4 ? n : 0; }
function main(): number {
  const o: O = { p: 0, q: 0 };
  const v = (o.p = 5);
  if (v !== 5 || o.p !== 5) return 1;
  o.q = o.p = 7;
  if (o.q !== 7 || o.p !== 7) return 2;
  const xs = [0, 0];
  let i = 1;
  const w = (xs[i] = xs[0] = 3);
  if (w !== 3 || xs.join() !== "3,3") return 3;
  let sum = 0;
  while ((o.p = next()) !== 0) { sum += o.p; }
  if (sum !== 6 || o.p !== 0) return 4;
  const s = (o.s = "k");
  if (s.length !== 1 || o.s !== "k") return 5;
  const total = (xs[0] = 1) + (xs[1] = 2) + (o.q = 4);
  if (total !== 7) return 6;
  return 0;
}
