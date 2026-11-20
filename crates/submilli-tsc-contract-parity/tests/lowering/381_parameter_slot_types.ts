// result: 0
// An optional or defaulted parameter's slot holds `undefined` beside the
// type TypeScript declares it with, whatever that type (INT-037): `unknown`,
// an alias of a union, a literal union, an enum, an object, an array, a
// function, a type parameter, `null`, a default that may be `undefined`
// itself; a rest parameter of a readonly array.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type MaybeNumber = number | undefined;
type Pair = { a: number; b: string };
enum Color {
  Red,
  Green,
}
function anything(x: unknown = "d"): string {
  return typeof x;
}
function aliased(x?: MaybeNumber): number {
  return x === undefined ? -1 : x;
}
function aliasedDefault(x: MaybeNumber = 2): number {
  return x === undefined ? -1 : x * 2;
}
function literal(x: "a" | "b" = "a"): string {
  return x;
}
function color(c: Color = Color.Green): number {
  return c;
}
function pair(p: Pair = { a: 1, b: "x" }): string {
  return p.b + String(p.a);
}
function list(xs: string[] = ["q"]): number {
  return xs.length;
}
function call(f: (n: number) => number = (n) => n + 1): number {
  return f(1);
}
function generic<T>(x: T, y: T = x): T {
  return y;
}
function nothing(x: null = null, y?: undefined): string {
  return String(x) + String(y);
}
function readonlyRest(...xs: readonly string[]): string {
  return xs.join("");
}
function boolean(flag = false): string {
  return flag ? "on" : "off";
}
function big(n: bigint = 2n): bigint {
  return n * 2n;
}
function undefinedDefault(b: string | undefined = undefined, c: number | undefined = 1): string {
  return String(b) + String(c);
}
function main(): number {
  check(anything() === "string" && anything(1) === "number" && anything(undefined) === "string", 1);
  check(aliased() === -1 && aliased(3) === 3, 2);
  check(aliasedDefault() === 4 && aliasedDefault(undefined) === 4 && aliasedDefault(5) === 10, 3);
  check(literal() === "a" && literal("b") === "b", 4);
  check(color() === 1 && color(Color.Red) === 0, 5);
  check(pair() === "x1" && pair({ a: 2, b: "y" }) === "y2", 6);
  check(list() === 1 && list([]) === 0, 7);
  check(call() === 2 && call((n) => n * 10) === 10, 8);
  check(generic(3) === 3 && generic("a", "b") === "b", 9);
  check(nothing() === "nullundefined", 10);
  check(readonlyRest("a", "b") === "ab", 12);
  check(boolean() === "off" && boolean(true) === "on", 13);
  check(big() === 4n && big(3n) === 6n, 14);
  check(undefinedDefault() === "undefined1" && undefinedDefault("x", undefined) === "x1", 15);
  return failed;
}
