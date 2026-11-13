// result: {"value":"a","done":false}
// A method called on a union of two instances of one interface of the
// global scope: each value of the union is an `Iterator`, and `next` is
// its method. (The back end dispatches it since `b13b1727`, SUB-2274;
// it writes the result's keys in sorted order, `{"done":false,
// "value":"a"}`, an upstream defect, row `sorted-keys`.)
function g(x: Iterator<number> | Iterator<string>): string {
  return JSON.stringify(x.next());
}
function main(): string {
  const parts = "a,b".split(",");
  return g(parts.values());
}
