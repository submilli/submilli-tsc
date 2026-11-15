// result: 1
// sites: 6
// `(t && lit) || d` with `t` of a type parameter, at a `false` `t`.
// Row `and-falsy-operand` of docs/divergences.md §7: the back end runs it otherwise.
function f<T>(t: T, lit: 0 | 1, d: 0 | 1): string {
  return String((t && lit) || d);
}
function main(): string {
  return f(false, 1, 1);
}
