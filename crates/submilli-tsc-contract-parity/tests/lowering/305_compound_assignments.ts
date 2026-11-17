// result: 0
// Compound assignments of locals and globals (INT-020): each the
// operator on the target's read and the value, written back; `+=` that
// TypeScript types `string` concatenates.
let g = 10;
let gs = "a";
let gb = 7n;
function main(): number {
  let x = 1;
  x += 2; if (x !== 3) return 1;
  x -= 1; if (x !== 2) return 2;
  x *= 5; if (x !== 10) return 3;
  x /= 4; if (x !== 2.5) return 4;
  x **= 2; if (x !== 6.25) return 5;
  x %= 4; if (x !== 2.25) return 6;
  let y = 7;
  y <<= 2; if (y !== 28) return 7;
  y >>= 1; if (y !== 14) return 8;
  y >>>= 1; if (y !== 7) return 9;
  y &= 3; if (y !== 3) return 10;
  y |= 8; if (y !== 11) return 11;
  y ^= 1; if (y !== 10) return 12;
  let w = -1; w >>>= 28; if (w !== 15) return 13;
  g += 5; if (g !== 15) return 14;
  gs += 1; if (gs !== "a1") return 15;
  let s = "q"; s += true; s += null; if (s !== "qtruenull") return 16;
  gb *= 3n; gb -= 1n; if (gb !== 20n) return 17;
  let k = 2n; k **= 64n; if (k !== 18446744073709551616n) return 18;
  let i = 0; let sum = 0;
  while (i < 5) { sum += i; i += 1; }
  if (sum !== 10) return 19;
  return 0;
}
