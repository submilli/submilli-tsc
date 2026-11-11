// throws: ReferenceError
// A global whose type is an interface of static dispatch (`Console`),
// read before its declaration has run: a ReferenceError, as for a global
// of any other type (script 69). Upstream defect, row
// `static-binding-tdz`: the back end gives a value of such an interface by
// its type and reads no global, so the run prints `x` and goes on.
function early(): Console {
  return out;
}
early().log("x");
const out = console;
function main(): number {
  return 0;
}
