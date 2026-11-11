// result: 0
// A generic function that calls itself and other generic functions.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function nth<T>(x: T, n: number): T {
  if (n === 0) {
    return x;
  }
  return nth(x, n - 1);
}
function ping<T>(x: T, n: number): T {
  if (n === 0) {
    return x;
  }
  return pong(x, n - 1);
}
function pong<T>(x: T, n: number): T {
  if (n === 0) {
    return x;
  }
  return ping(x, n - 1);
}
function main(): number {
  check(nth(3, 100) === 3, 1);
  check(nth("deep", 500) === "deep", 2);
  check(ping(true, 7), 3);
  check(pong(1.5, 8) === 1.5, 4);
  return failed;
}
