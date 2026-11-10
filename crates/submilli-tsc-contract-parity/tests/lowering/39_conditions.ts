// result: 0
// Conditions that narrow no read: equalities, `boolean` parameters, a
// `boolean` local of a loop, an assignment of a narrower value.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function isThree(n: number): number {
  if (n === 3) {
    return 1;
  }
  return 0;
}
function notThree(n: number): number {
  if (n !== 3) {
    return n;
  }
  return 0;
}
function choose(b: boolean, x: number, y: number): number {
  if (!b) {
    return y;
  }
  return x;
}
function countTo(limit: number): number {
  let done = false;
  let n = 0;
  while (!done) {
    n = n + 1;
    done = n === limit;
  }
  return n;
}
function loopWhile(b: boolean): number {
  let n = 0;
  while (b) {
    n = n + 1;
    if (n > 4) {
      break;
    }
  }
  return n;
}
function one(): 1 {
  return 1;
}
function widen(): number {
  let v = 0;
  v = one();
  v = v + 1;
  return v;
}
function main(): number {
  check(isThree(3) === 1, 1);
  check(isThree(4) === 0, 2);
  check(notThree(5) === 5, 3);
  check(notThree(3) === 0, 4);
  check(choose(true, 1, 2) === 1, 5);
  check(choose(false, 1, 2) === 2, 6);
  check(countTo(6) === 6, 7);
  check(loopWhile(true) === 5, 8);
  check(loopWhile(false) === 0, 9);
  check(widen() === 2, 10);
  return failed;
}
