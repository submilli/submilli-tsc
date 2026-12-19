// result: 0
// A member of a value of a utility type over a type parameter, read
// through the utility at the parameter's base constraint (INT-088, I-429,
// D-523): a property, a method, a keyed read, an optional chain and
// patterns; and `Partial<U> & { … }` of an array-bounded `U`, the
// contract's intersection (I-393).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class P {
  v = 1;
  w = 2;
  m(): number {
    return 3;
  }
}
class Q extends P {
  x = 9;
}
function rest<T extends P>(t: T): number {
  const { v, ...others } = t;
  return v + others.w;
}
function omitted<T extends P>(o: Omit<T, "v">): number {
  return o.w;
}
function picked<T extends P>(o: Pick<T, "m" | "w">): number {
  return o.m() + o.w;
}
interface R {
  w?: number;
  s: string;
}
function partial<T extends R>(o: Partial<T>): number {
  return o.w ?? 7;
}
function maybe<T extends R>(o: Partial<T> | undefined): number {
  return o?.w ?? 3;
}
function byKey<T extends R>(o: Readonly<T>, k: "s"): string {
  return o[k] + o["s"];
}
// (PRF-020, D-933) `Readonly<…>`: a `P`, whose members are required, is
// passed, and a writable optional member takes no required one
// (`writable-member-invariance`).
function defaulted<T extends P>(o: Readonly<Partial<T>>): number {
  const { w = 5 } = o;
  return w;
}
function counted<U extends number[]>(o: Partial<U> & { t?: 1 }): number {
  let n = 0;
  for (const x of o) {
    if (x !== undefined) {
      n += x;
    }
  }
  return n + (o.t ?? 0) + o.length;
}
function first<U extends number[]>(o: Partial<U> & { t?: 1 }): number {
  const y = o[0];
  return (y ?? 0) + (o.t ?? 5);
}
function second<U extends [number, string]>(o: Partial<U> & { t?: 1 }): string {
  return o[1] ?? "z";
}
function nested<T extends { w: number }>(o: Partial<Readonly<T>>): number {
  return o.w ?? 0;
}
function restOf<T extends { v?: number; w: number }>(o: Readonly<T>): number {
  const { w, ...r } = o;
  return w + (r.v ?? 10);
}
type A = { k: "a"; w: number };
type B = { k: "b"; w: string };
function unionBound<T extends A | B>(o: Partial<T>): string {
  const w = o.w;
  return String(w) + String(o["k"]);
}
function main(): number {
  check(rest(new P()) === 3, 1);
  check(rest(new Q()) === 3, 2);
  check(omitted(new P()) === 2, 3);
  check(picked(new Q()) === 5, 4);
  check(partial({ s: "a" }) === 7, 5);
  check(partial({ w: 1, s: "a" }) === 1, 6);
  check(maybe({ w: 4, s: "" }) + maybe(undefined) === 7, 7);
  check(byKey({ s: "ab" }, "s") === "abab", 8);
  check(defaulted(new P()) === 2 && defaulted({}) === 5, 9);
  check(counted([1, 2]) === 5, 10);
  check(first([4, 2]) === 9, 11);
  check(first([]) === 5, 12);
  check(second([4, "q"]) === "q", 13);
  check(nested({ w: 3 }) === 3 && nested({}) === 0, 14);
  check(restOf({ w: 1 }) === 11 && restOf({ v: 2, w: 1 }) === 3, 15);
  check(unionBound({ k: "a", w: 1 }) === "1a", 16);
  check(unionBound({ k: "b" }) === "undefinedb", 17);
  return failed;
}
