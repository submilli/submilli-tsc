// throws: RangeError
// console: 2e+0 2
// NaN as the digits of a number's formatting is 0 (ToIntegerOrInfinity):
// toExponential and toFixed format with no digit, and toPrecision, whose
// digits are 1 to 100, throws RangeError. Upstream defect, row
// `nan-digits`: the back end reads NaN as the omitted argument
// (toExponential gives 1.5e+0, toPrecision 1.5) and its toFixed throws.
function main(): number {
  console.log((1.5).toExponential(NaN), (1.5).toFixed(NaN));
  console.log((1.5).toPrecision(NaN));
  return 0;
}
