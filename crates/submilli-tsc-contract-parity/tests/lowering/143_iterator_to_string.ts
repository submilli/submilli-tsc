// result: [object Array Iterator]
// `Object#toString` of an array's iterator gives its tag, as JavaScript's
// `Object.prototype.toString` does (`Symbol.toStringTag` of the array
// iterator's prototype). (The back end gave `[object Object]` until
// `b13b1727`, row `iterator-to-string`, SUB-2275.)
function s(x: Iterator<string>): string {
  return x.toString();
}
function main(): string {
  return s("a,b".split(",").values());
}
