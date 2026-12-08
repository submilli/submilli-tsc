// result: 0
// Row `missing-value` (INT-010) on the reads the issues it owned found
// throwing before their check: a string's element past its end under `??`
// (I-296), a match array's group that took no part under a pattern's
// default (I-300), a missing key through `Partial<T>[keyof T]` (I-314), a
// union's read that one member reads through an index signature (I-379),
// a logical assignment to a missing key (I-501), and an optional member
// read by a type parameter's key of one name (I-511).
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function pastTheEnd(s: string): string {
  return s["-1"] ?? "q";
}
function groups(): string {
  const m = "ab".match(/(a)(x)?/);
  if (m !== null) {
    const [w, g1 = "G", g2 = "H"] = m;
    return w + g1 + g2;
  }
  return "none";
}
function partial<T>(o: Partial<T>, k: keyof T): string | undefined {
  const v = o[k];
  return v === undefined || v === null ? undefined : String(v);
}
interface A {
  x: number;
}
function stringOrRecord(u: string | Record<string, number>): number {
  return u.length ?? -1;
}
function interfaceOrRecord(u: A | Record<string, number>): number {
  return u.x ?? -1;
}
function heldUnionRead(u: A | Record<string, number>): number {
  const r = u.x;
  return r ?? -1;
}
function unionReadInTest(u: A | Record<string, number>): string {
  return u.x ? "t" : "f";
}
function elementOfUnion(u: string | number[]): number {
  return u[0] === undefined ? 1 : 2;
}
function logical(): string {
  const w: { [k: string]: number } = {};
  const k: string = "q";
  const t = (w[k] ??= 3);
  const u = (w["r"] ||= 4);
  return `${t}${u}${w.q}${w.r}`;
}
function byKey<Q extends "a">(o: { a?: number }, k: Q): number {
  return o[k] ?? 3;
}
function heldByKey<Q extends "a">(o: { a?: number }, k: Q): number {
  const r = o[k];
  return r ?? 3;
}
function testByKey<Q extends "a">(o: { a?: number }, k: Q): number {
  return o[k] ? 1 : 2;
}
function assignByKey<Q extends "a">(o: { a?: number }, k: Q): number {
  o[k] ??= 3;
  return o[k] ?? 0;
}
function orAssignByKey<Q extends "a">(o: { a?: number }, k: Q): number {
  o[k] ||= 4;
  return o[k] ?? 0;
}
function checkedByKey<Q extends "a">(o: { a?: number }, k: Q): string {
  if (o[k] !== undefined) {
    return String(o[k]);
  }
  return "u";
}
interface WithOptional {
  f?: () => number;
}
function optionalByKey<K extends "f">(i: WithOptional, k: K): boolean {
  return i[k] === undefined;
}
class P {
  m(): number {
    return 1;
  }
  n?(): number;
}
function methodByKey<K extends "m" | "n">(p: P, k: K): boolean {
  return p[k] !== undefined;
}
function partialPattern<T>(t: Partial<T>, k: keyof T): number {
  const { [k]: b } = t;
  return b === undefined ? 1 : 2;
}
function boundPattern<T extends Record<string, number>>(t: T, k: string): number {
  const { [k]: b } = t;
  return 0;
}
function boundPatternUsed<T extends Record<string, number>>(t: T, k: string): number {
  const { [k]: b } = t;
  return b + 1;
}
function throwsMissing(f: () => void): boolean {
  try {
    f();
  } catch (e) {
    return e instanceof Error && e.name === "MissingValueError";
  }
  return false;
}
function main(): number {
  check(pastTheEnd("ab") === "q", "I-296");
  check(groups() === "aaH", "I-300");
  check(partial<{ a: number }>({}, "a") === undefined, "I-314, missing");
  check(partial<{ a: number }>({ a: 2 }, "a") === "2", "I-314, present");
  check(stringOrRecord({}) === -1, "I-379, string or record, missing");
  check(stringOrRecord("abc") === 3, "I-379, string");
  check(stringOrRecord({ length: 5 }) === 5, "I-379, record, present");
  check(interfaceOrRecord({}) === -1, "I-379, interface or record, missing");
  check(interfaceOrRecord({ x: 7 }) === 7, "I-379, interface");
  check(heldUnionRead({}) === -1, "I-379, held");
  check(unionReadInTest({}) === "f" && unionReadInTest({ x: 1 }) === "t", "I-379, test");
  check(elementOfUnion([]) === 1 && elementOfUnion("") === 1 && elementOfUnion([4]) === 2, "I-379, elements");
  check(logical() === "3434", "I-501");
  check(byKey({}, "a") === 3 && byKey({ a: 1 }, "a") === 1, "I-511, ??");
  check(heldByKey({}, "a") === 3, "I-511, held");
  check(testByKey({}, "a") === 2 && testByKey({ a: 1 }, "a") === 1, "I-511, test");
  check(assignByKey({}, "a") === 3, "I-511, ??=");
  check(orAssignByKey({}, "a") === 4, "I-511, ||=");
  check(checkedByKey({}, "a") === "u" && checkedByKey({ a: 1 }, "a") === "1", "I-511, checked");
  check(optionalByKey({}, "f"), "I-314, an interface's optional member by a key");
  check(!methodByKey(new P(), "n") && methodByKey(new P(), "m"), "I-314, a class's optional method by a key");
  check(partialPattern<{ a: number }>({}, "a") === 1 && partialPattern<{ a: number }>({ a: 1 }, "a") === 2, "I-314, a pattern");
  check(boundPattern({}, "z") === 0, "a pattern's held generic read, unused");
  check(throwsMissing(() => boundPatternUsed({}, "z")) && boundPatternUsed({ z: 1 }, "z") === 2, "a pattern's held generic read, used");
  return failures;
}
