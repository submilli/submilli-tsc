// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function oddSumBelow(limit: number): number {
  let i = 0;
  let odd = 0;
  while (i < 100) {
    i = i + 1;
    if ((i & 1) < 1) {
      continue;
    }
    if (i > limit) {
      break;
    }
    odd = odd + i;
  }
  return odd;
}
function main(): number {
  check(oddSumBelow(9) === 25, 1);
  check(oddSumBelow(0) === 0, 2);
  check(oddSumBelow(1000) === 2500, 3);
  return failed;
}
