// result: NaN
// `main` returns a member of a script's number enum whose value is NaN.
enum E {
  A = 0 / 0,
}
function main(): E {
  return E.A;
}
