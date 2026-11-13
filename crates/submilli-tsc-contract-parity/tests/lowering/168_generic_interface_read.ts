// result: 0
// Properties read through a script's generic interface at a type
// parameter: `n.w`, and `n.v` returned at the parameter. Row
// `generic-interface-at-parameter`: codegen failed internally ("validator
// environment descriptor is not registered") until SUB-2288's fix
// (`aa40a204`).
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
