// warns: `toString` of the type `() => number` is not used by string conversion, which calls `toString(): string`
// result: 0
// Members and keys left of the full lowering (INT-096): an element of a
// union of a class's instance and a typed array or an array by a numeric
// name, read, written and in a pattern (I-479); a constant of a name of the
// global scope by a key, in parentheses and after a comma, in the order
// JavaScript evaluates the operands (I-407); a method, a field's function
// and a tuple's `length` of a generic element whose constraint is an
// object type literal, and a pattern of one (I-405); a write, a compound assignment, an update
// and a logical assignment by a type parameter's key of one name, and that
// key's read under `as const` (I-470); and `Object`'s member of a union of
// objects whose members differ from `Object`'s, by name, or beside a
// built-in's value, by `Object`'s method (I-470).
let out = "";
function log(s: string): number {
  out += s;
  return 0;
}
function K<T>(k: T): T {
  out += "k";
  return k;
}
function R<T>(r: T): T {
  out += "r";
  return r;
}

class A {
  0 = 1;
}
class B {
  1.5 = 2;
  4294967295 = 3;
}
function byteOrClass(u: A | Uint8Array): number {
  return u[0];
}
function fractional(u: B | number[]): number {
  return u[1.5];
}
function pastIndexes(u: B | number[]): number {
  return u[4294967295];
}
function chained(u: A | Uint8Array | undefined): number | undefined {
  return u?.[0];
}
function pattern(u: A | number[]): number {
  const { 0: z } = u;
  return z;
}
function bytePattern(u: A | Uint8Array): number {
  const { 0: z } = u;
  return z;
}
function defaulted(u: A | number[]): number {
  const { 0: z = 5 } = u;
  return z;
}
function fractionalPattern(u: B | number[]): number {
  const { 1.5: q } = u;
  return q;
}
function threeWays(u: A | number[] | Uint8Array): number {
  return u[0];
}
function defaultedFraction(u: B | number[]): number {
  const { 1.5: q = 8 } = u;
  return q;
}
function oneConstant<Q extends "EPSILON">(k: Q): number {
  return (log("c"), Number)[k];
}
// (PRF-021, D-935) union-member-write: the writes are in the branch of
// each kind of receiver (O-25 rejects a write through the union); the
// read is still the union's.
function written(u: A | Uint8Array): number {
  if (u instanceof Uint8Array) {
    u[0] = 9;
    u[0] += 2;
  } else {
    u[0] = 9;
    u[0] += 2;
  }
  return u[0];
}
function narrowed(u: A | Uint8Array): number {
  const v = u[0];
  return typeof v === "number" ? v * 2 : -1;
}

function constants(n: number): number {
  const k: "MAX_SAFE_INTEGER" | "EPSILON" = n === 0 ? "EPSILON" : "MAX_SAFE_INTEGER";
  const c = "EPSILON";
  let i = 0;
  const a = (i++, Number)[k];
  const b = Number["EPSILON"];
  const d = (Number)["EPSILON"];
  const e = (Number)[c];
  const f = (i++, Number)[c];
  const g = (Number satisfies NumberConstructor)["MAX_SAFE_INTEGER"];
  const h = Number![c];
  if (i !== 2) return 100;
  if (b !== Number.EPSILON || d !== b || e !== b || f !== b || h !== b) return 101;
  if (g !== Number.MAX_SAFE_INTEGER) return 102;
  return a === Number.EPSILON ? 0 : a === Number.MAX_SAFE_INTEGER ? 1 : 103;
}
function keyedEPSILON(): "EPSILON" {
  log("k");
  return "EPSILON";
}
function constantOrder(): number {
  out = "";
  const v = (log("a"), (log("b"), Number))[keyedEPSILON()];
  return v === Number.EPSILON && out === "abk" ? 0 : 1;
}

interface I {
  o: { x: number; m(): number; f: () => number };
  p: { x: number; m(): number; f: () => number; q?: string };
}
interface J {
  t: [number, string];
  u: readonly [boolean];
}
class C {
  x = 5;
  m(): number {
    return this.x + 1;
  }
  f = (): number => 3;
}
function method<Q extends "o">(i: I, k: Q): number {
  return i[k].m();
}
function members<Q extends "o" | "p">(i: I, k: Q): number {
  return i[k].m() + i[k].f() + i[k].x;
}
function held<Q extends "o">(i: I, k: Q): number {
  const v = i[k];
  return v.f() + v.m();
}
function optional<Q extends "o">(i: I | undefined, k: Q): number | undefined {
  return i?.[k].m();
}
function tupleLength<Q extends "t" | "u">(j: J, k: Q): number {
  return j[k].length;
}
function elementPattern<Q extends "o">(i: I, k: Q): number {
  const { x, m } = i[k];
  return x + m();
}
type LetterMap = { A: string; B: number };
type LetterCaller<Q extends keyof LetterMap> = {
  [P in Q]: { letter: Record<P, LetterMap[P]>; caller: (x: Record<P, LetterMap[P]>) => void };
}[Q];
function correlated<Q extends keyof LetterMap>({ letter, caller }: LetterCaller<Q>): void {
  caller(letter);
}

function assigned<Q extends "length">(xs: number[], k: Q): number {
  xs[k] = 1;
  return xs.length;
}
function compound<Q extends "length">(xs: number[], k: Q): number {
  const v = (xs[k] -= 2);
  return v * 10 + xs.length;
}
function postfix<Q extends "length">(xs: number[], k: Q): number {
  const v = xs[k]--;
  return v * 10 + xs.length;
}
function prefix<Q extends "length">(xs: number[], k: Q): number {
  const v = --xs[k];
  return v * 10 + xs.length;
}
function logical<Q extends "length">(xs: number[], k: Q): number {
  xs[k] &&= 1;
  xs[k] ??= 5;
  return xs.length;
}
function keyOrder<Q extends "length">(xs: number[], k: Q): number {
  out = "";
  R(xs)[K(k)] -= 1;
  return out === "rk" ? xs.length : -1;
}
function asConst<Q extends "length">(xs: number[], k: Q): number {
  const t = [xs[k], 1] as const;
  const u: readonly [number, 1] = t;
  return u[0] + u[1];
}

interface T1 {
  toString(x?: string): string;
}
interface R1 {
  toString(radix?: string): string;
  r: 1;
}
interface S1 {
  toString(): number;
  s: 1;
}
interface W {
  toString(): string;
  w: number;
}
function byName(u: T1 | R1): string {
  return u.toString("q");
}
function ofOtherResult(u: T1 | S1): string | number {
  return u.toString();
}
function withBuiltIns(u: W | number[] | Error | Map<string, number>): string {
  return u.toString();
}
function withPrimitive(u: T1 | number): string {
  return u.toString();
}

function main(): number {
  const bytes = new Uint8Array(2);
  bytes[0] = 7;
  if (byteOrClass(new A()) !== 1 || byteOrClass(bytes) !== 7) return 1;
  if (fractional(new B()) !== 2 || pastIndexes(new B()) !== 3) return 2;
  if (chained(bytes) !== 7 || chained(new A()) !== 1 || chained(undefined) !== undefined) return 3;
  if (pattern(new A()) !== 1 || pattern([5]) !== 5) return 4;
  if (bytePattern(new A()) !== 1 || bytePattern(bytes) !== 7) return 5;
  if (defaulted(new A()) !== 1 || defaulted([6]) !== 6 || defaulted([]) !== 5) return 6;
  if (fractionalPattern(new B()) !== 2) return 7;
  if (written(new A()) !== 11 || written(new Uint8Array(1)) !== 11) return 8;
  if (narrowed(new A()) !== 2 || narrowed(bytes) !== 14) return 9;
  if (constants(0) !== 0 || constants(1) !== 1) return 10;
  if (constantOrder() !== 0) return 11;
  const i: I = { o: new C(), p: { x: 1, m: (): number => 2, f: () => 4 } };
  if (method(i, "o") !== 6) return 12;
  if (members(i, "o") !== 14 || members(i, "p") !== 7) return 13;
  if (held(i, "o") !== 9) return 14;
  if (optional(i, "o") !== 6 || optional(undefined, "o") !== undefined) return 15;
  const j: J = { t: [1, "a"], u: [true] };
  if (tupleLength(j, "t") !== 2 || tupleLength(j, "u") !== 1) return 16;
  const plain: I = { o: { x: 1, m: (): number => 2, f: () => 4 }, p: { x: 3, m: () => 4, f: () => 5 } };
  if (elementPattern(plain, "o") !== 3) return 29;
  out = "";
  correlated<"A">({ letter: { A: "x" }, caller: (x) => log(x.A) });
  correlated<"B">({ letter: { B: 4 }, caller: (x) => log(String(x.B)) });
  if (out !== "x4") return 30;
  if (threeWays(new A()) * 100 + threeWays([2]) + threeWays(bytes) !== 109) return 31;
  if (defaultedFraction([1]) !== 8 || defaultedFraction(new B()) !== 2) return 33;
  out = "";
  if (oneConstant("EPSILON") !== Number.EPSILON || out !== "c") return 34;
  if (assigned([1, 2, 3], "length") !== 1) return 17;
  if (compound([1, 2, 3, 4], "length") !== 22) return 18;
  if (postfix([1, 2, 3], "length") !== 32) return 19;
  if (prefix([1, 2, 3], "length") !== 22) return 20;
  if (logical([1, 2, 3], "length") !== 1) return 21;
  if (keyOrder([1, 2, 3], "length") !== 2) return 22;
  if (asConst([1, 2], "length") !== 3) return 23;
  const t: T1 = {
    toString(x?: string): string {
      return "t" + (x ?? "");
    },
  };
  const r: R1 = {
    r: 1,
    toString(radix?: string): string {
      return "r" + (radix ?? "");
    },
  };
  const s: S1 = {
    s: 1,
    toString(): number {
      return 7;
    },
  };
  if (byName(t) !== "tq" || byName(r) !== "rq") return 24;
  if (ofOtherResult(t) !== "t" || ofOtherResult(s) !== 7) return 25;
  const w: W = {
    w: 1,
    toString(): string {
      return "w";
    },
  };
  if (withBuiltIns([1, 2]) !== "1,2" || withBuiltIns(new Error("m")) !== "Error: m") return 26;
  if (withBuiltIns(new Map()) !== "[object Map]" || withBuiltIns(w) !== "w") return 27;
  if (withPrimitive(t) !== "t" || withPrimitive(5) !== "5") return 28;
  return 0;
}
