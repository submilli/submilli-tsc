// result: 5
// A number passed where a `Partial<T>` is expected: TypeScript infers `T`
// from the number, whose `Partial` is the object type of a number's
// members, and JavaScript passes the number through. (Until `00c48549`,
// INT-041's re-pin, the back end cast the result to that object type,
// which a number fails: SUB-2263, row `built-in-object-slot`.)
function par<T>(x: Partial<T>): Partial<T> {
  return x;
}
function main(): string {
  return String(par(5));
}
