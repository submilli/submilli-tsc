// result: 0
// Math.round gives the nearest integer, a tie toward +Infinity: the
// largest double below 0.5 rounds to 0, and an integer is returned
// unchanged, also past 2^52. Row `math`: until `3f7ba121` (SUB-2249) the
// back end computed floor(x + 0.5), whose sum rounds (1, and the even
// neighbor).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  check(Math.round(0.49999999999999994) === 0, 1);
  check(Math.round(4503599627370497) === 4503599627370497, 2);
  check(Math.round(-4503599627370497) === -4503599627370497, 3);
  check(Math.round(9007199254740991) === 9007199254740991, 4);
  return failed;
}
