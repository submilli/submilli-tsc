// result: 2
// A `main` whose result is a union of number literals is a function as any
// other. Upstream defect, row `main-number-literal-union`: the back end's
// entry shim expects a reference where the function returns the number,
// and the module it emits does not load.
function main(): 1 | 2 {
  return 2;
}
