// throws: ReferenceError
// A global whose type is an interface of static dispatch (`Console`), read
// before its declaration has run: a ReferenceError, as for a global of any
// other type (script 69). Until `b13b1727` the back end gave a value of
// such an interface by its type and read no global, so the run printed `x`
// and went on (row `static-binding-tdz`, SUB-2246).
function early(): Console {
  return out;
}
early().log("x");
const out = console;
function main(): number {
  return 0;
}
