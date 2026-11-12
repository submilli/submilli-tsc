// result: 5
// A number passed where a `Partial<T>` is expected: TypeScript infers `T`
// from the number, whose `Partial` is the object type of a number's
// members, and JavaScript passes the number through. (The back end at
// the pin casts the result to that object type, which a number fails:
// the upstream defect of row `built-in-object-slot`.)
function par<T>(x: Partial<T>): Partial<T> {
  return x;
}
function main(): string {
  return String(par(5));
}
