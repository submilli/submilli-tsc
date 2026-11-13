// result: 14
// An interface whose base is an alias of a function type (CD-005, D-220:
// any base TypeScript accepts), called through the call signature it
// inherits. Upstream defect, row `function-type-base` (SUB-2287): the back
// end at `b13b1727` fails in codegen ("type nesting exceeds the compiler
// limit of 512 levels").
type Fn = (x: number) => number;
interface FnOp extends Fn {}
function applyFn(f: FnOp, x: number): number {
  return f(x);
}
function double(x: number): number {
  return x * 2;
}
function main(): number {
  return applyFn(double, 7);
}
