// result: 0
// console: u 1 2
// The built-in classes of INT-123's re-pin reached as a type parameter's
// bound and in unions (review round 1): a method of a union of a
// built-in class beside a value of the global scope (`RegExp`,
// `TextEncoder`, a `Temporal` type) and a script's interface, dispatched
// by the class; an accessor read and written off a value of a type
// parameter whose bound is a built-in class (`t.size`, `t.lastIndex`,
// `this.m.size`); a built-in method only tested, read by a key of one
// name that is no literal (the receiver, then the key); and `Console`'s
// `log` beside another object's method, read by name.
let failed = 0;
let trace = "";
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Tests {
  test(s: string): boolean;
}
interface Encodes {
  encode(s: string): Uint8Array;
}
interface Shows {
  toString(): string;
}
function tests(u: RegExp | Tests, s: string): boolean {
  return u.test(s);
}
function encodes(u: TextEncoder | Encodes): number {
  return u.encode("ab").length;
}
function shows(u: Temporal.PlainDate | Shows): string {
  return u.toString();
}
function size<T extends Map<string, number>>(t: T): number {
  return t.size;
}
function bump<T extends RegExp>(t: T): string {
  t.lastIndex = 1;
  t.lastIndex++;
  t.lastIndex += 2;
  return t.source + t.lastIndex;
}
function year<T extends Temporal.PlainDate>(t: T): number {
  return t.year;
}
class Held<M extends Set<number>> {
  constructor(public m: M) {}
  count(): number {
    return this.m.size;
  }
}
function rec<T>(t: T): T {
  trace += "r";
  return t;
}
function key(): "get" {
  trace += "k";
  return "get";
}
interface Logger {
  log(...a: unknown[]): void;
}
let logged = 0;
const mine: Logger = {
  log: (...a: unknown[]) => {
    logged += a.length;
  },
};
function pick(b: boolean): Console | Logger {
  return b ? console : mine;
}
function main(): number {
  check(tests(/a/, "cat") === true, 1);
  check(tests({ test: (s: string) => s === "x" }, "cat") === false, 2);
  check(encodes(new TextEncoder()) === 2, 3);
  check(encodes({ encode: (s: string) => new Uint8Array(5) }) === 5, 4);
  check(shows(Temporal.PlainDate.from("2020-01-02")) === "2020-01-02", 5);
  check(shows({ toString: () => "mine" }) === "mine", 6);
  const m = new Map<string, number>();
  m.set("a", 1);
  check(size(m) === 1, 7);
  check(bump(/ab/g) === "ab4", 8);
  check(year(Temporal.PlainDate.from("2021-03-04")) === 2021, 9);
  const s = new Set<number>();
  s.add(1);
  s.add(2);
  check(new Held(s).count() === 2, 10);
  const k = "has";
  const j = "exec";
  check(typeof s[k] === "function", 11);
  check(typeof /a/[j] === "function", 12);
  check(typeof rec(m)[key()] === "function" && trace === "rk", 13);
  if (m[k]) {
    trace += "t";
  }
  check(trace === "rkt", 14);
  pick(true).log("u", 1, 2);
  pick(false).log("u", 1, 2);
  check(logged === 3, 15);
  return failed;
}
