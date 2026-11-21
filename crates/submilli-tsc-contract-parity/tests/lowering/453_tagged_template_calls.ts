// result: 0
// A tagged template is the call of its tag (INT-045, CD-016): the template
// object first, then each substitution, on every call path: a function of
// the script, a generic one at an inferred or a written type argument,
// a closure held by a local or returned by a call, a field's function, a
// value of a union of function types, a dispatched field, a value of the
// global scope with a call signature, an intrinsic, a function of the
// global scope's namespaces, a parameter that is optional or a rest one,
// a tag the cooked and raw strings are read through, and one nested in
// another's substitution.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function tag(s: readonly string[], x: number, y: number): string {
  return s[0] + x + s[1] + y + s[2];
}
function g<T>(s: readonly string[], x: T): T {
  return x;
}
function opt(s: readonly string[], x: number = 7): number {
  return x;
}
function rest(s: readonly string[], ...v: number[]): string {
  return s.length + ":" + v.join(",");
}
function wrap(s: readonly string[], ...v: string[]): string {
  return s[0] + (v.length > 0 ? v[0] + s[1] : "");
}
const local = (s: readonly string[], n: number): number => s.length * 10 + n;
function pick(): (s: readonly string[]) => string {
  return (s: readonly string[]): string => "picked " + s[0];
}
const o = { m: (s: readonly string[], x: number): string => "m:" + s.join(",") + x };
type F = ((s: readonly string[]) => number) | ((s: readonly string[]) => string);
function either(n: boolean): F {
  return n ? (s: readonly string[]): number => s.length : (s: readonly string[]): string => s[0];
}
interface A {
  kind: "a";
  f: (s: readonly string[]) => string;
}
interface B {
  kind: "b";
  g: number;
  f: (s: readonly string[], n?: number) => string;
}
function dispatched(v: A | B): string {
  return v.f`x${1}y`;
}
function main(): number {
  check(tag`a${1}b${2}c` === "a1b2c", 1);
  check(g`${3}` === 3, 2);
  check(g<string>`a${"x"}b` === "x", 3);
  check(opt`a` === 7, 4);
  check(opt`a${2}b` === 2, 5);
  check(rest`a${1}b${2}c${3}` === "4:1,2,3", 6);
  check(rest`` === "1:", 7);
  check(local`a${1}b` === 21, 8);
  check(pick()`z` === "picked z", 9);
  check(o.m`a${1}b` === "m:a,b1", 10);
  check(either(true)`a` === 1, 11);
  check(either(false)`s` === "s", 12);
  const a: A = { kind: "a", f: (s) => "A:" + s.join("|") };
  const b: B = { kind: "b", g: 1, f: (s, n) => "B:" + s.join("|") + String(n) };
  check(dispatched(a) === "A:x|y", 13);
  check(dispatched(b) === "B:x|y1", 14);
  check(String`abc` === "abc", 15);
  check(JSON.stringify`a${undefined}b` === "[\"a\",\"b\"]", 16);
  check(Object.keys`ab`.join(",") === "0", 17);
  check(Array.from`abc`.join(",") === "abc", 18);
  check(wrap`<a${wrap`[${"b"}]`}c>` === "<a[b]c>", 19);
  return failed;
}
