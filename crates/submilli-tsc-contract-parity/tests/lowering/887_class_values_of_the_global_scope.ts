// result: 0
// A class of the global scope read as a value (INT-071, D-730): `Map`,
// `Set` and `Error`, which the prelude declares as classes with no value
// of their names beside them, are the contract's `ClassValue`, an
// `unknown`: a function to `typeof`, itself by `===`, text in a
// template; `RegExp`, `TextEncoder` and a `Temporal` type are the values
// the prelude declares, as before; a static method called through the
// class and read as a value; at a place of any object that names no
// member (`object`, `{}`, an interface of none, a union with primitive
// types; D-737).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id(x: unknown): unknown {
  return x;
}
function isFunction(c: object): boolean {
  return typeof c === "function";
}
interface Empty {}
function atEmpty(c: {}): string {
  return typeof c;
}
function atInterface(c: Empty | null): boolean {
  return c === Map;
}
function atUnion(c: object | string | undefined): string {
  return typeof c;
}
function main(): number {
  const s: unknown = Set;
  const m: unknown = Map;
  check(typeof s === "function", 1);
  check(s === Set, 2);
  check(s !== m, 3);
  check(id(Map) === m, 4);
  check(typeof Map === "function", 5);
  check(JSON.stringify([s, 1]) === "[null,1]", 6);
  check(String(m) === "function Map() { [native code] }", 7);
  const e: unknown = Error;
  check(typeof e === "function", 9);
  check(e !== s, 10);
  const xs: unknown[] = [];
  xs.push(Map);
  check(xs[0] === m, 11);
  let u: unknown = 1;
  u = Set;
  check(u === s, 13);
  check((Map as unknown) === m, 14);
  check(Map !== undefined, 15);
  check(isFunction(Map), 16);
  const t = `${Set}`;
  const b = !Map;
  const v = void Map;
  check(t.length > 0 && !b && v === undefined, 17);
  const R = RegExp;
  const r = new R("a");
  const enc: unknown = TextEncoder;
  const date: unknown = Temporal.PlainDate;
  check(r.test("cat") && typeof enc === "function" && typeof date === "function", 18);
  const g = Map.groupBy([1, 2, 3], (n: number) => (n % 2 === 0 ? "e" : "o"));
  const f = Map.groupBy;
  check(g.size === 2 && typeof f === "function", 19);
  const pair: [unknown, unknown] = [id(Map), id(Set)];
  check(pair[0] === Map && pair[1] !== Map, 20);
  const o: { c: unknown } = { c: s };
  check(o.c === Set, 21);
  const te: unknown = TypeError;
  check(te !== e && typeof te === "function", 23);
  check(atEmpty(Set) === "function" && atInterface(Map) && !atInterface(null), 24);
  check(atUnion(Error) === "function" && atUnion("s") === "string", 25);
  const and: unknown = Map && 1;
  const kept: number = (Set) && 2;
  let later: unknown = 0;
  later ||= Map;
  check(and === 1 && kept === 2 && later === Map, 26);
  return failed;
}
