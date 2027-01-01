// result: 12
// A type parameter's default and a `const` type parameter decide a call's
// type arguments, as the checker resolves them: the functions are generic
// functions as any other.
function keep<T = number>(x: T): T {
  return x;
}
function literal<const T>(x: T): T {
  return x;
}
function size<T extends string = string>(x: T): number {
  return x.length;
}
function main(): number {
  return keep(5) + literal(4) + size("abc");
}
