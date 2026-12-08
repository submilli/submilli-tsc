// result: 0
// The chain forms of I-314, I-467 and I-511 that INT-010 left to INT-140
// (D-766): a `?.` of a generic read by a key of a type parameter (of a
// `Partial`, of an interface's optional function, of a class's optional
// method, of an interface's optional object), and of a union's element
// that an array's index signature reads (as a chain's base and as a later
// step, alone and under `??`), and of an element by a key that names an
// element or a declared member, each missing and present.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function h<T>(o: Partial<T>, k: keyof T): string | undefined {
  return o[k]?.toString();
}
interface I {
  f?: () => number;
}
function call<K extends "f">(i: I, k: K): number | undefined {
  return i[k]?.();
}
class C {
  m(): number {
    return 1;
  }
  n?(): number;
}
function callC<K extends "m" | "n">(p: C, k: K): number | undefined {
  return p[k]?.();
}
class A {
  0 = "a0";
  x = 1;
}
function union(u: A | number[]): string | undefined {
  return u[0]?.toString();
}
function inner(o: { u: A | number[] }): string | undefined {
  return o?.u[0]?.toString();
}
function innerOr(o: { u: A | number[] }): string {
  return o?.u[0]?.toString() ?? "-";
}
function byKey(xs: { x: number }[], k: 0 | "length"): string {
  return xs[k]?.toString() ?? "none";
}
function lengthOrOne<K extends "length">(xs: number[], k: K): number {
  xs[k] ??= 1;
  return xs.length;
}
interface J {
  o?: { m(): number };
}
function opt<Q extends "o">(i: J, k: Q): number | undefined {
  return i[k]?.m();
}
function main(): number {
  check(h<{ a: number }>({}, "a") === undefined && h<{ a: number }>({ a: 2 }, "a") === "2", "I-314 Partial");
  check(call({}, "f") === undefined && call({ f: () => 3 }, "f") === 3, "I-314 interface key");
  check(callC(new C(), "n") === undefined && callC(new C(), "m") === 1, "I-314 class key");
  check(union([]) === undefined && union([4]) === "4" && union(new A()) === "a0", "I-467");
  check(inner({ u: [] }) === undefined && inner({ u: [5] }) === "5" && inner({ u: new A() }) === "a0", "I-467, a later step");
  check(innerOr({ u: [] }) === "-" && innerOr({ u: [5] }) === "5", "I-467, a later step under ??");
  check(byKey([], 0) === "none" && byKey([{ x: 1 }], "length") === "1" && byKey([{ x: 1 }], 0) === "[object Object]", "a key of an element and a member");
  check(lengthOrOne([1, 2], "length") === 2 && lengthOrOne([], "length") === 0, "a declared member's ??=");
  check(opt({}, "o") === undefined && opt({ o: { m: () => 5 } }, "o") === 5, "I-511");
  return failures;
}
