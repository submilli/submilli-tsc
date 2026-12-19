// result: 0
// A pattern's reads that the value decides (INT-060): a union with a
// primitive, an object type a string is a value of, objects of two
// readings, a type parameter's and a generic intersection's value, each
// in a binding and an assignment pattern; a defaulted property an object
// literal lacks; a method of the script's interface read through a
// pattern; and a default that reads an earlier name (I-290).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
// (PRF-020, D-933: `length` is readonly, O-22 rejects a string at a
// writable `length`.)
function unions(w: string | string[], t: { readonly length: number }): string {
  const { length } = w;
  const { length: n } = t;
  let m = 0;
  ({ length: m } = w);
  return `${length}${n}${m}`;
}
function twoReadings(o: { a: number; b: string } | { a: string }): string {
  const { a } = o;
  let b: number | string = 0;
  ({ a: b } = o);
  return `${a}${b}`;
}
function generic<T extends { a: number }>(t: T, u: T & { e?: number }): number {
  const { a } = t;
  const { a: ua, e = 2 } = u;
  let b = 0;
  ({ a: b } = t);
  return a + ua + e + b;
}
function strings<S extends string>(s: S): number {
  const { length } = s;
  return length;
}
function fresh(): string {
  const { b = 2 } = {};
  let d = 0;
  ({ d = 3 } = {});
  const { e = 4, g } = { g: 1 };
  return `${b}${d}${e}${g}`;
}
interface Counter {
  next(): number;
  base: number;
}
function methods(c: Counter): number {
  const { next, base } = c;
  return next() + base;
}
function earlier(xs: number[]): string {
  const [a, d = a + 1] = xs;
  let p = 0;
  let q = 0;
  [p, q = p * 2] = xs;
  return `${a}${d}${p}${q}`;
}
function numericNames(s: string, w: string | string[]): string {
  const { "-1": a = "q", "1": b } = s;
  const { "1": c } = w;
  let d = "";
  ({ "0": d } = w);
  return `${a}${b}${c}${d}`;
}
function bounded<S extends string>(s: S): string {
  const { "-1": c = "d", "1.5": e = "e" } = s;
  return c + e;
}
function main(): number {
  check(unions("abc", "xy") === "323", 1);
  check(unions(["a"], [1, 2, 3, 4]) === "141", 2);
  check(twoReadings({ a: 1, b: "s" }) === "11", 3);
  check(twoReadings({ a: "z" }) === "zz", 4);
  check(generic({ a: 1 }, { a: 2 }) === 6, 5);
  check(generic({ a: 1 }, { a: 2, e: 5 }) === 9, 6);
  check(strings("hello") === 5, 7);
  check(fresh() === "2341", 8);
  let calls = 0;
  check(methods({ next: () => ++calls, base: 10 }) === 11, 9);
  check(earlier([4]) === "4548", 10);
  check(earlier([4, 9]) === "4949", 11);
  check(numericNames("xy", "ab") === "qyba", 12);
  check(numericNames("xy", ["p", "q"]) === "qyqp", 13);
  check(bounded("zz") === "de", 14);
  return failed;
}
