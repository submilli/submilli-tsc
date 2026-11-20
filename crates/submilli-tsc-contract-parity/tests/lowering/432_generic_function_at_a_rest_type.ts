// result: 5
// A generic function of fixed parameters converted to a function type with
// a rest parameter (INT-038): `InstantiateFunction` at `T = number`, held
// at `(...xs: number[]) => number`; JavaScript gives `id` its first
// argument. The back end passes the packed array (SUB-1828, I-219), as it
// does a plain function of fixed parameters there.
function id<T>(x: T): T {
  return x;
}
function main(): number {
  const f: (...xs: number[]) => number = id;
  return f(5, 6);
}
