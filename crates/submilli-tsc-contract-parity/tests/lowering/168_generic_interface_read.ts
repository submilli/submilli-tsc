// result: 0
// Properties read through a script's generic interface at a type
// parameter: `n.w`, and `n.v` returned at the parameter. Upstream defect,
// row `generic-interface-at-parameter` (SUB-2288, I-128): codegen fails
// internally ("validator environment descriptor is not registered").
interface N<T> {
  v: T;
  w: number;
}
function f<U>(n: N<U>): number {
  return n.w;
}
function g<U>(n: N<U>): U {
  return n.v;
}
function main(): number {
  return 0;
}
