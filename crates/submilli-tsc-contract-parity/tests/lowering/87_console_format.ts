// result: 0
// console: x is 5
// console: -0
// console: { a: 1 }
// console: [ 1, 's', null ]
// console: [Function: inc]
// console.log of a format string and of values that are no strings, as a
// JavaScript host prints them (node: `%s` and `%d` substituted, negative
// zero, an object, an array and a function inspected). Upstream defect,
// row `console-format`: the back end prints each argument as String gives
// it, joined by a space.
function inc(n: number): number {
  return n + 1;
}
function main(): number {
  console.log("%s is %d", "x", 5);
  console.log(-0);
  console.log(JSON.parse("{\"a\":1}"));
  console.log(JSON.parse("[1,\"s\",null]"));
  console.log(inc);
  return 0;
}
