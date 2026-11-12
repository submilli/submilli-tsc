// result: 2
// A generic function declared to return a union of number literals: its
// result is cast at the call, as upstream's rule has it for every union.
// Upstream defect, row `main-number-literal-union`: the back end keeps
// such a union as the number and the cast expects a reference, so the
// module it emits does not load.
function pick<T>(x: T): 1 | 2 {
  return 2;
}
function main(): string {
  return String(pick(0));
}
