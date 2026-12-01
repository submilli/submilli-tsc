// result: 0
// The forms of INT-103's error roots that run: an instantiation expression
// whose type arguments' error a directive suppresses, which TypeScript
// instantiates nothing of and JavaScript erases (the value itself, I-521);
// the fix of a call under TS2722 of a member ending a chain of its own in
// parentheses, of a generic argument (I-483); a generic call of a closure
// inside an object literal (I-519's fixed form); values typed through an
// alias (I-482's fixed forms).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Gen {
  <T>(x: T): T;
}
interface Bounded {
  <T extends string>(x: T): T;
}
function id<T>(x: T): T {
  return x;
}
function idString<T extends string>(x: T): T {
  return x;
}
function take(v: {}): number {
  return typeof v === "function" ? 1 : 2;
}
function viaGen(h: Gen): number {
  // @ts-ignore
  const k = h<number, string>;
  return typeof k === "function" ? 10 : 20;
}
function viaBounded(h: Bounded): number {
  // @ts-ignore
  const k = h<number>;
  return k("abcd").length;
}
function viaMaybe(h: Gen | undefined): number {
  // @ts-ignore
  const k = h<number, string>;
  return typeof k === "function" ? 30 : 40;
}
type H<T> = { at?: (i: T) => T };
function asserted<T>(x: { h: H<T> } | undefined, t: T): T {
  return (x?.h.at!)(t);
}
function viaClosure<T extends { w?: number }>(o: { a?: (x: T) => void }, t: T): number {
  if (o.a) {
    o.a(t);
  }
  return 2;
}
type S = number;
function mk(): S {
  return 4;
}
function main(): number {
  // @ts-ignore
  const k = id<number, string>;
  check(typeof k === "function", 1);
  // @ts-ignore
  const s = idString<number>;
  check(s("abc").length === 3, 2);
  check(viaGen(id) === 10, 3);
  check(viaBounded(idString) === 4, 4);
  // @ts-ignore
  check(take(id<number, string>) === 1, 5);
  check(viaMaybe(id) === 30 && viaMaybe(undefined) === 40, 10);
  check(asserted({ h: { at: (i: number): number => i * 2 } }, 21) === 42, 6);
  let n = 0;
  check(viaClosure({ a: (x: { w?: number }): void => { n = 7; } }, {}) === 2 && n === 7, 7);
  const t = mk();
  const o = { t, k: 1 as unknown as S };
  check(o.t + o.k === 5, 8);
  const r = [mk()];
  check(r[0] === 4, 9);
  return failed;
}
