// result: 2
// A generic function declared to return a union of number literals: its
// result is in the number's own slot, so the call casts nothing
// (upstream's rule since SUB-2264, `Type::is_boxed_union`; row
// `main-number-literal-union`). Until INT-036 the lowering cast every
// union's result from the erased slot, and the module did not load.
function pick<T>(x: T): 1 | 2 {
  return 2;
}
function main(): string {
  return String(pick(0));
}
