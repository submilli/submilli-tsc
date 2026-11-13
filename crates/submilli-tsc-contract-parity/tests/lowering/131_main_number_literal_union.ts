// result: 2
// A `main` whose result is a union of number literals is a function as any
// other. Until `b13b1727` the back end's entry shim expected a reference
// where the function returns the number, and the module did not load (row
// `main-number-literal-union`, SUB-2264; the generic function of script
// 137 still fails).
function main(): 1 | 2 {
  return 2;
}
