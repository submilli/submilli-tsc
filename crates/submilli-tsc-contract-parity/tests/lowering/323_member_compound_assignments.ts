// result: 0
// Compound assignments of properties and elements (INT-034): the target's
// receiver and key held, the target read, the operator on the read and the
// value, the result written back by the route an `=` takes: a field, an
// element of an array, a tuple and a record, a property of the global
// scope's interfaces and classes (`Array#length` shortened, `RegExp#lastIndex`
// of a class since SUB-2580, INT-123) and of
// the script's, every operator, `+=` that TypeScript types `string`.
interface Counter { n: number; label: string }
type O = { v: number; b: bigint; s: string };
function main(): number {
  const o: O = { v: 7, b: 3n, s: "" };
  o.v -= 1; o.v *= 4; o.v /= 3; o.v %= 5; o.v **= 2;
  if (o.v !== 9) return 1;
  o.v <<= 2; o.v >>= 1; o.v >>>= 0; o.v &= 7; o.v |= 8; o.v ^= 3;
  if (o.v !== 9) return 2;
  let w = { v: -1, b: 0n, s: "" }; w.v >>>= 28;
  if (w.v !== 15) return 3;
  o.b += 2n; o.b *= 3n; o.b -= 1n; o.b **= 2n;
  if (o.b !== 196n) return 4;
  o.s += 1; o.s += true; o.s += null; o.s += "x";
  if (o.s !== "1truenullx") return 5;
  const xs = [1, 2, 3];
  let i = 1;
  xs[i] += 10; xs[0] -= 1; xs[2] *= xs[1];
  if (xs.join() !== "0,12,36") return 6;
  xs.length -= 1;
  if (xs.length !== 2) return 7;
  const t: [number, string] = [1, "a"];
  t[0] += 4; t[1] += "b";
  if (t[0] !== 5 || t[1] !== "ab") return 8;
  const r: Record<string, number> = { a: 1 };
  const key = "a";
  r[key] += 1; r["a"] *= 5;
  if (r.a !== 10) return 9;
  const c: Counter = { n: 1, label: "c" };
  c.n += 41; c.label += c.n;
  if (c.label !== "c42") return 10;
  const re = /a/g;
  re.lastIndex += 3;
  if (re.lastIndex !== 3) return 11;
  const total = (o.v += 1) + (xs[0] += 2);
  if (total !== 12 || o.v !== 10 || xs[0] !== 2) return 12;
  return 0;
}
