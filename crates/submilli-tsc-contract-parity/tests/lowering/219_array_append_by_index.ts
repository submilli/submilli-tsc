// result: 2
// A write at an array's length appends (INT-019): JavaScript grows the
// array. Upstream defect, row `array-index-append` (SUB-2339): the back end
// throws a `RangeError`.
function main(): number {
  const xs: number[] = [];
  xs.push(1);
  xs[1] = 2;
  return xs.length;
}
