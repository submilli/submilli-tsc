// result: 0
// console: in main
// A `main` with a type parameter is a function as any other. Until
// `b13b1727` the back end's entry shim called `main` with no type
// argument, and the module did not load (row `generic-main`, SUB-2248).
function main<T>(): number {
  console.log("in main");
  return 0;
}
