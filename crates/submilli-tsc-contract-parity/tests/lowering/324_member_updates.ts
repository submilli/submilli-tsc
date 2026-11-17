// result: 0
// Prefix and postfix updates of properties and elements (INT-034): a
// postfix update's value is the read, a prefix one's the new value; the
// receiver and the key are evaluated once (`xs[i++]++`), as statements
// and as values, of numbers and bigints, on fields, elements of arrays and
// `Uint8Array`s and the global scope's properties.
type O = { n: number; big: bigint };
function main(): number {
  const o: O = { n: 1, big: 10n };
  const a = o.n++;
  const b = ++o.n;
  if (a !== 1 || b !== 3 || o.n !== 3) return 1;
  o.n--; --o.n;
  if (o.n !== 1) return 2;
  const c = o.big--;
  const d = --o.big;
  if (c !== 10n || d !== 8n) return 3;
  const xs = [5, 6, 7];
  let i = 0;
  xs[i++]++;
  xs[i++] += 10;
  ++xs[i];
  if (xs.join() !== "6,16,8" || i !== 2) return 4;
  const bytes = new Uint8Array(2);
  bytes[0]++; bytes[1]--;
  const e = bytes[1]++;
  if (bytes[0] !== 1 || e !== 255 || bytes[1] !== 0) return 5;
  const ys = [1, 2, 3, 4];
  const before = ys.length--;
  if (before !== 4 || ys.length !== 3) return 6;
  let sum = 0;
  const counts = [0];
  while (counts[0]++ < 3) { sum += counts[0]; }
  if (sum !== 6 || counts[0] !== 4) return 7;
  return 0;
}
