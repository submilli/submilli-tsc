// result: 0
// Number formatting at negative zero and at values that are no finite
// number: toExponential writes no sign for -0, and toPrecision of NaN or
// an infinity is its name, whatever the precision (the precision's range
// is checked after). The back end wrote `-0e+0` and checked the range
// first (RangeError) until `b13b1727` (row `number-format-edges`,
// SUB-2255).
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
  check((-0).toExponential() === "0e+0", 1);
  check((-0).toExponential(2) === "0.00e+0", 2);
  check((-0).toFixed(2) === "0.00", 3);
  check((-0).toPrecision(2) === "0.0", 4);
  check((1 / 0).toPrecision(200) === "Infinity", 5);
  check((-1 / 0).toPrecision(0) === "-Infinity", 6);
  check((0 / 0).toPrecision(101) === "NaN", 7);
  return failed;
}
