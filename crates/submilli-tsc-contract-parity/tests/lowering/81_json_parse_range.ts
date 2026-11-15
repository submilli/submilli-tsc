// result: 0
// console: 1.7976931348623157e+308
// console: Infinity
// console: -Infinity
// A JSON number outside the double range is read as an infinity
// (ECMA-262: the number's value as a double). Row `json-parse-range`: the
// back end's parser threw RangeError until `3f7ba121` (SUB-2247).
function main(): number {
  console.log(String(JSON.parse("1.7976931348623157e308")));
  console.log(String(JSON.parse("1e400")));
  console.log(String(JSON.parse("-1e400")));
  return 0;
}
