// throws: SyntaxError
// console: 2
// A rest parameter of a type parameter's type whose function throws
// after it read its arguments (INT-050): `JSON.parse` of no JSON.
function check<T extends unknown[]>(...args: T): number {
  console.log(String(args.length));
  const parsed: unknown = JSON.parse(args.length > 1 ? "{" : "1");
  return typeof parsed === "number" ? parsed : 0;
}
function main(): number {
  return check(1, "a");
}
