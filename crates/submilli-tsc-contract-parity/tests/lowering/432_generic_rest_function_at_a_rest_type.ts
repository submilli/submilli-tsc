// result: 2
// A generic function of a rest parameter converted to a function type
// with a rest parameter (INT-038): `InstantiateFunction` at `T =
// number`, held at `(...xs: number[]) => number`; JavaScript gives
// `count` every argument in its rest.
// A function of fixed parameters there is rejected since PRF-018 (row
// `rest-and-overrides`, O-35(b), D-918): a function type of a rest
// parameter is satisfied only by a function of as many declared
// parameters, the last a rest too.
function count<T>(...xs: T[]): number {
  return xs.length;
}
function main(): number {
  const f: (...xs: number[]) => number = count;
  return f(5, 6);
}
