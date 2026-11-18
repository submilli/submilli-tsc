// result: 2
// A write at an array's length appends (INT-019): JavaScript grows the
// array. Row `array-index-append`: until `00c48549` (SUB-2339, INT-041's
// re-pin) the back end threw a `RangeError`.
function main(): number {
  const xs: number[] = [];
  xs.push(1);
  xs[1] = 2;
  return xs.length;
}
