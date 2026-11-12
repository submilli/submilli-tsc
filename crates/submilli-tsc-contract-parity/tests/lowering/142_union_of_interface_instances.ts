// result: {"value":"a","done":false}
// A method called on a union of two instances of one interface of the
// global scope: each value of the union is an `Iterator`, and `next` is
// its method. (The back end at the pin fails in codegen, "method
// dispatch was not registered": it dispatches a method only on a
// receiver of the interface's own type, an upstream defect, row
// `union-receiver-dispatch`.)
function g(x: Iterator<number> | Iterator<string>): string {
  return JSON.stringify(x.next());
}
function main(): string {
  const parts = "a,b".split(",");
  return g(parts.values());
}
