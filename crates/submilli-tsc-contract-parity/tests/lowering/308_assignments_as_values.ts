// result: 0
// An assignment of a local or a global used as a value (INT-020): its
// value, held, written and read back, evaluated once.
let g = 0;
let n = 0;
function next(): number { n = n + 1; return n < 4 ? n : 0; }
function main(): number {
  let x = 1;
  const y = (x = 3); if (y !== 3 || x !== 3) return 1;
  const z = (g = 4); if (z !== 4 || g !== 4) return 2;
  let a = 0; let b = 0;
  a = b = 5; if (a !== 5 || b !== 5) return 3;
  const w = (x += 2); if (w !== 5 || x !== 5) return 4;
  let s: string | number = 1;
  const t = (s = "k"); if (t !== "k" || s.length !== 1) return 5;
  let m = 0; let sum = 0;
  while ((m = next()) !== 0) { sum = sum + m; }
  if (sum !== 6) return 6;
  let p: number | null = null;
  if ((p = 7) > 6) { if (p + 1 !== 8) return 7; } else { return 8; }
  return 0;
}
