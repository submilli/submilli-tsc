// result: 0
// console: in main
// A `main` with a type parameter is a function as any other. Upstream
// defect, row `generic-main`: the back end's entry shim calls `main` with
// no type argument, and the module it emits does not load.
function main<T>(): number {
  console.log("in main");
  return 0;
}
