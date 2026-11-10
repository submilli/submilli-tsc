// result: 0
// Functions called only by name, never as values: a recursion 2,000 deep
// and a function of ten parameters called 4,000 times.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function depth(n: number): number {
  if (n < 1) {
    return 0;
  }
  return 1 + depth(n - 1);
}
function sum10(a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number): number {
  return a + b + c + d + e + f + g + h + i + j;
}
function main(): number {
  check(depth(2000) === 2000, 1);
  let total = 0;
  let k = 0;
  while (k < 4000) {
    total = total + sum10(k, 1, 1, 1, 1, 1, 1, 1, 1, 1);
    k = k + 1;
  }
  check(total === 7998000 + 36000, 2);
  return failed;
}
