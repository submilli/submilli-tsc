// result: 0
// Prefix and postfix updates of locals and globals (INT-020, row
// `prefix-update`): `x++` gives the old value, `++x` the new one; a
// bigint's one is a bigint.
let g = 0;
function main(): number {
  let x = 1;
  x++; if (x !== 2) return 1;
  x--; if (x !== 1) return 2;
  const a = x++; if (a !== 1 || x !== 2) return 3;
  const b = ++x; if (b !== 3 || x !== 3) return 4;
  const c = --x; if (c !== 2 || x !== 2) return 5;
  const d = x--; if (d !== 2 || x !== 1) return 6;
  ++x; --x; if (x !== 1) return 7;
  g++; ++g; if (g !== 2) return 8;
  const e = g--; if (e !== 2 || g !== 1) return 9;
  let n = 1n; n++; ++n; if (n !== 3n) return 10;
  const f = n--; if (f !== 3n || n !== 2n) return 11;
  const h = --n; if (h !== 1n) return 12;
  let m: number | undefined = 4;
  if (m !== undefined) { m++; }
  if (m !== 5) return 13;
  let i = 0; let total = 0;
  while (i < 4) { total = total + i++; }
  if (total !== 6 || i !== 4) return 14;
  let fl = 0.5; fl++; if (fl !== 1.5) return 15;
  return 0;
}
