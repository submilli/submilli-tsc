// result: 0
// A call of a value of a union of function types (INT-042): whatever
// function the value holds is called, through TypeScript's union
// signature; by a name, a parameter, an element, a field (one group and a
// dispatch's), under `!`, narrowed, and a union with an interface's call
// signature (`StringConstructor`), called through the value's own.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Either = ((x: number) => number) | ((x: number) => string);
function call(f: Either): string {
  return String(f(3));
}
function element(fs: Either[], i: number): string {
  return String(fs[i](5));
}
interface Holder {
  f: Either;
}
function field(h: Holder): string {
  return String(h.f(4));
}
type O = { toUpperCase: (() => string) | (() => number) };
function dispatched(x: string | O): string {
  return String(x.toUpperCase());
}
function asserted(f: Either | undefined): string {
  return String(f!(2));
}
function narrowed(f: ((x: number) => number) | string): string {
  if (typeof f === "string") {
    return f;
  }
  return String(f(6));
}
function mixed(g: StringConstructor | ((s: string) => string)): string {
  return g("x");
}
function two(g: StringConstructor | NumberConstructor): string {
  return String(g("12"));
}
function fewer(f: ((x: number) => number) | (() => number)): number {
  return f(5);
}
let log = "";
function effects(f: ((x: string) => void) | ((x: string) => void)): void {
  f("e");
}
let order = "";
function pick(f: Either): Either {
  order = order + "callee";
  return f;
}
function arg(n: number): number {
  order = order + ",arg";
  return n;
}
const local: Either = (x: number) => "l" + x;
let global: Either = (x: number) => x + 1;
function viaGlobal(): string {
  return String(global(1));
}
function untold(fs: (((x: number) => number) | ((y: number) => number))[]): number {
  return fs[0](1);
}
interface BrandI {
  m?(): number;
}
interface BrandJ {
  m(): string;
}
function brandOrObject(x: (string & BrandI) | BrandJ): string {
  return String(x.m!());
}
function voids(f: ((x: number) => void) | ((x: number) => number)): string {
  return String(f(2));
}
function tupleKey(t: [() => number]): number {
  return t["0"]();
}
function tupleTemplate(t: [number, () => number]): number {
  return t[`1`]();
}
function partAsserted(x: (string[] & { tag?: 1 }) | string): number {
  return x.indexOf!("a");
}
function fieldUnion(x: string | { indexOf: ((s: string) => number) | ((s: string) => boolean) }): string {
  return String(x.indexOf("a"));
}
function main(): number {
  check(call((x: number) => x + 1) === "4", 1);
  check(call((x: number) => "s" + x) === "s3", 2);
  check(element([(x: number) => x * 2, (x: number) => "q" + x], 0) === "10", 3);
  check(element([(x: number) => x * 2, (x: number) => "q" + x], 1) === "q5", 4);
  check(field({ f: (x: number) => x * 3 }) === "12", 5);
  check(dispatched("ab") === "AB", 6);
  check(dispatched({ toUpperCase: () => 7 }) === "7", 7);
  check(dispatched({ toUpperCase: () => "z" }) === "z", 8);
  check(asserted((x: number) => x - 1) === "1", 9);
  check(narrowed((x: number) => x * 2) === "12", 10);
  check(narrowed("s") === "s", 11);
  check(mixed(String) === "x", 12);
  check(mixed((s: string) => s + "!") === "x!", 13);
  check(two(Number) === "12", 14);
  check(two(String) === "12", 15);
  check(fewer((x: number) => x + 1) === 6, 16);
  check(fewer(() => 7) === 7, 17);
  effects((x: string) => {
    log = log + x;
  });
  check(log === "e", 18);
  check(String(pick((x: number) => x)(arg(1))) === "1" && order === "callee,arg", 19);
  check(String(local(9)) === "l9", 20);
  check(viaGlobal() === "2", 21);
  global = (x: number) => "g" + x;
  check(viaGlobal() === "g1", 22);
  check(voids((x: number) => x * 3) === "6", 23);
  check(untold([(y: number) => y + 4]) === 5, 24);
  check(brandOrObject({ m: () => "j" }) === "j", 25);
  check(tupleKey([() => 7]) === 7 && tupleTemplate([1, () => 5]) === 5, 26);
  check(partAsserted(["b", "a"]) === 1 && partAsserted("ca") === 1, 27);
  check(fieldUnion("ba") === "1" && fieldUnion({ indexOf: (s: string) => true }) === "true", 28);
  return failed;
}
