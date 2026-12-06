// result: 0
// `x instanceof C` of a class of the global scope the host makes the
// objects of (INT-071, D-730): `Map` and `Set` (classes of type
// parameters, tested at `unknown` for each), `RegExp`, `TextEncoder`,
// `TextDecoder` and a `Temporal` type (which the global scope renders as
// an interface beside the value of its name); the narrowed value's
// members, the negation, a subclass's instance and a union's arms.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function kind(x: Map<string, number> | Set<string> | number[]): number {
  if (x instanceof Map) {
    return 1 + x.size;
  }
  if (x instanceof Set) {
    return 20 + x.size;
  }
  return 300 + x.length;
}
function host(x: unknown): string {
  if (x instanceof RegExp) {
    return "r" + x.source;
  }
  if (x instanceof TextEncoder) {
    return "e" + x.encode("ab").length;
  }
  if (x instanceof TextDecoder) {
    return "d" + x.decode(new Uint8Array([104, 105]));
  }
  if (x instanceof Temporal.PlainDate) {
    return "p" + x.year;
  }
  if (x instanceof Temporal.Duration) {
    return "u" + x.hours;
  }
  if (x instanceof Map) {
    return "m";
  }
  if (x instanceof Set) {
    return "s";
  }
  return "none";
}
class Counter extends Map<string, number> {}
class Tags extends Set<string> {}
function not(x: Map<string, number> | string): number {
  if (!(x instanceof Map)) {
    return x.length;
  }
  return x.size + 10;
}
let runs = 0;
function once<T>(x: T): T {
  runs = runs + 1;
  return x;
}
function main(): number {
  check(kind(new Map([["a", 1]])) === 2, 1);
  check(kind(new Set(["a", "b"])) === 22, 2);
  check(kind([1, 2, 3]) === 303, 3);
  check(host(/abc/) === "rabc", 4);
  check(host(new RegExp("x", "g")) === "rx", 5);
  check(host(new TextEncoder()) === "e2", 6);
  check(host(new TextDecoder()) === "dhi", 7);
  check(host(new Temporal.PlainDate(2020, 2, 3)) === "p2020", 8);
  check(host(Temporal.Duration.from({ hours: 4 })) === "u4", 9);
  check(host(new Map<string, number>()) === "m", 10);
  check(host(new Set<number>()) === "s", 11);
  check(host({}) === "none", 12);
  check(host("abc") === "none", 13);
  check(host(null) === "none", 14);
  check(host(undefined) === "none", 15);
  check(host([1]) === "none", 16);
  check(host(() => 1) === "none", 17);
  check(host(new Counter()) === "m", 18);
  check(host(new Tags()) === "s", 19);
  check(not("abc") === 3, 20);
  check(not(new Map([["a", 1]])) === 11, 21);
  const m: Map<string, number> = new Counter();
  check(m instanceof Counter, 22);
  check(!(new Map<string, number>() instanceof Counter), 23);
  check(once(new Set<string>()) instanceof Set, 24);
  check(runs === 1, 25);
  const u: unknown = new Uint8Array(1);
  check(!(u instanceof Map) && !(u instanceof RegExp), 26);
  const d: unknown = new Temporal.PlainDate(2020, 2, 3);
  check(!(d instanceof Temporal.PlainTime), 27);
  check(d instanceof Temporal.PlainDate ? d.month === 2 : false, 28);
  const e: unknown = new Error("e");
  check(!(e instanceof Map) && e instanceof Error, 29);
  const w: Map<string, number> | Set<number> | RegExp = /a/g;
  check(w instanceof RegExp && w.global, 30);
  check(d instanceof (Temporal)["PlainDate"] && !(e instanceof (Temporal)["PlainDate"]), 31);
  return failed;
}
