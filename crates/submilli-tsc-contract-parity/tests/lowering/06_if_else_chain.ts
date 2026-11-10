// result: 0
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function classify(n: number): number {
  if (n < 0) {
    return 0;
  } else if (n < 10) {
    return 1;
  } else if (n < 100) {
    return 2;
  } else {
    return 3;
  }
}
function sign(n: number): number {
  if (n < 0) return -1
  else if (n > 0) return 1
  return 0
}
function main(): number {
  check(classify(-5) === 0, 1);
  check(classify(3) === 1, 2);
  check(classify(42) === 2, 3);
  check(classify(500) === 3, 4);
  check(sign(-2) === -1, 5);
  check(sign(2) === 1, 6);
  check(sign(0) === 0, 7);
  return failed;
}
