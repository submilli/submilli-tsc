// result: 0
// Bigint literals and the operators on two bigints (INT-020): a literal
// of any base is its decimal digits, a negative one a negation.
function main(): number {
  const a = 0x10n; const b = -3n; const z = 0n;
  if (a * b !== -48n) return 1;
  if (a + 12345678901234567890n !== 12345678901234567906n) return 2;
  if (!(a > b) || !(b <= z) || a < b) return 3;
  if (a / 3n !== 5n || a % 3n !== 1n || -7n / 2n !== -3n) return 4;
  if (2n ** 10n !== 1024n) return 5;
  if ((a & 3n) !== 0n || (a | 1n) !== 17n || (a ^ 1n) !== 17n) return 6;
  if ((a << 2n) !== 64n || (a >> 2n) !== 4n) return 7;
  if (-a !== -16n || ~a !== -17n) return 8;
  if (0b101n !== 5n || 0o17n !== 15n || 1_000n !== 1000n) return 9;
  if (z !== 0n || -z !== 0n) return 10;
  return 0;
}
