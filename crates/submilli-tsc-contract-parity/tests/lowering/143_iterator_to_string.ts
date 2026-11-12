// result: [object Array Iterator]
// `Object#toString` of an array's iterator gives its tag, as JavaScript's
// `Object.prototype.toString` does (`Symbol.toStringTag` of the array
// iterator's prototype). (The back end at the pin gives `[object
// Object]`, an upstream defect, row `iterator-to-string`.)
function s(x: Iterator<string>): string {
  return x.toString();
}
function main(): string {
  return s("a,b".split(",").values());
}
