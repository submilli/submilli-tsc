// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function n(x: number): number {
  return x;
}
function main(): number {
  const a = n(12);
  const b = n(10);
  check((a & b) === 8, 1);
  check((a | b) === 14, 2);
  check((a ^ b) === 6, 3);
  check(a << 1 === 24, 4);
  check(a >> 2 === 3, 5);
  check(b >>> 1 === 5, 6);
  check(n(-8) >> 1 === -4, 7);
  check(n(-8) >>> 28 === 15, 8);
  check(n(1) << 31 === -2147483648, 9);
  return failed;
}
