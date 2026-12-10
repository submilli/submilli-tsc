// result: 0
// A read that may find no value, stored through `||` and `&&`, a cast,
// `satisfies` or a parameter's default, or held in a function's own
// local before the store, takes `undefined` where its value goes into a
// check or a place whose type names `undefined` (INT-144, I-694, I-695,
// I-696, I-702, I-703, I-707); with a carrier's other operand of a type
// with room for `undefined`; an `&&`, `||` or widening cast going into an
// argument, a constructor's, a contextual literal's member or element, or
// a member TypeScript narrows nothing of.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let G: number | undefined = 0;
function ored(xs: number[], c: boolean): number {
  G = (c && xs[5]) || xs[7];
  return G ?? 3;
}
function anded(xs: number[], ok: true | undefined): number {
  G = ok && xs[5];
  return G === undefined ? 19 : 0;
}
function defaultOred(xs: number[], c: boolean, p: number | undefined = (c && xs[5]) || xs[7]): number {
  return p ?? 17;
}
function localOred(a: number | undefined, xs: number[]): number {
  const v = a || xs[7];
  return v ?? 18;
}
function heldLocal(xs: number[]): number {
  const v = xs[5];
  G = v;
  return G ?? 4;
}
function toUnknown(xs: number[]): number {
  return (xs[3] as unknown) === undefined ? 5 : 6;
}
function widening(xs: number[]): number {
  G = xs[5];
  const r = (G as number | string) ?? 1;
  return typeof r === "number" ? r : 0;
}
function widenedLocal(xs: number[]): number {
  G = xs[5];
  const v = G as number | string;
  const r = v ?? 4;
  return typeof r === "number" ? r : 0;
}
function satisfied(xs: number[]): number {
  const o: { v: number | undefined } = { v: xs[5] } satisfies { v: number | undefined };
  return o.v ?? 4;
}
function plainDefault(xs: number[], p: number | undefined = xs[5]): number {
  return p ?? 2;
}
function callbackDefault(xs: number[]): number {
  const f: (p?: number) => number = (p = xs[5]) => p ?? 4;
  return f();
}
function takesCallback(cb: (p?: number) => number): number {
  return cb();
}
function passedDefault(xs: number[]): number {
  return takesCallback((p = xs[5]) => (p === undefined ? 20 : p));
}
function andHeld(xs: number[], h: number | undefined): number {
  G = xs[5];
  const r = G && h;
  return r ?? 30;
}
function unknownBranch(xs: number[], c: boolean, u: unknown): number {
  G = xs[5];
  return (c ? G : u) === undefined ? 31 : 32;
}
function satisfiedCast(xs: number[]): number {
  G = xs[5];
  const r = ((G satisfies number) as number | string) ?? 33;
  return typeof r === "number" ? r : 0;
}
type Into = number | string | undefined;
let H2: number | undefined = 0;
function taken(v: Into): number {
  return v === undefined ? 1 : 2;
}
class Takes {
  n: number;
  constructor(v: Into) {
    this.n = v === undefined ? 1 : 2;
  }
}
function intoPlaces(xs: number[], hd: { v: Into }[], i: number): number {
  G = xs[5];
  H2 = 0;
  const a = taken(G && 1);
  const b = taken(G as number | string);
  const c = new Takes(G && 1).n;
  const o: { a?: Into } = { a: G && 1 };
  const d = o.a === undefined ? 1 : 2;
  const arr: Into[] = [G as number | string];
  const e = arr[0] === undefined ? 1 : 2;
  hd[i + 0].v = G && 1;
  const g = hd[0].v === undefined ? 1 : 2;
  const h = taken(H2 || G);
  return a * 1000000 + b * 100000 + c * 10000 + d * 1000 + e * 100 + g * 10 + h;
}
let Z: 0 | undefined = 0;
function zeroAnd(zs: 0[]): number {
  Z = zs[5];
  const r = Z && 1;
  return ((Z && 1) ?? 5) + (r === undefined ? 10 : 20);
}
function ownAnd(xs: number[]): number {
  G = xs[5] && 1;
  return ((xs[5] && 1) ?? 2) + (G ?? 30);
}
// A chain TypeScript narrows to `never` by a check of the same reference,
// at a check through `&&` or a cast to `unknown` (I-669): `undefined`.
interface Px { x: number }
function neverChains(xs: Px[], i: number, c: boolean): number {
  const v = xs[i];
  let n = 0;
  if (v?.x === undefined && (c && v?.x) === undefined) n += 1;
  if (v?.x === undefined && (v?.x as unknown) === undefined) n += 100;
  return n;
}
function main(): number {
  check(ored([], true) === 3, 1);
  check(ored([0, 0, 0, 0, 0, 0, 0, 8], false) === 8, 2);
  check(anded([], true) === 19, 3);
  check(anded([], undefined) === 19, 15);
  check(anded([0, 0, 0, 0, 0, 5], true) === 0, 16);
  check(defaultOred([], true) === 17, 4);
  check(localOred(undefined, []) === 18, 5);
  check(localOred(2, []) === 2, 6);
  check(heldLocal([]) === 4, 7);
  check(heldLocal([0, 0, 0, 0, 0, 6]) === 6, 8);
  check(toUnknown([]) === 5, 9);
  check(widening([]) === 1, 10);
  check(widenedLocal([]) === 4, 11);
  check(satisfied([]) === 4, 12);
  check(plainDefault([]) === 2, 13);
  check(callbackDefault([]) === 4, 14);
  check(passedDefault([]) === 20, 17);
  check(passedDefault([0, 0, 0, 0, 0, 1]) === 1, 18);
  // The same with the value present.
  const eight = [0, 1, 2, 3, 4, 5, 6, 7];
  check(ored(eight, true) === 5, 19);
  check(defaultOred(eight, true) === 5, 20);
  check(defaultOred(eight, false) === 7, 21);
  check(toUnknown(eight) === 6, 22);
  check(widening(eight) === 5, 23);
  check(widenedLocal(eight) === 5, 24);
  check(satisfied(eight) === 5, 25);
  check(plainDefault(eight) === 5, 26);
  check(plainDefault([], 9) === 9, 27);
  check(callbackDefault(eight) === 5, 28);
  // Carriers whose other operand may be `undefined`, `satisfies` under a
  // widening cast.
  check(andHeld([], 3) === 30, 29);
  check(andHeld(eight, 3) === 3, 30);
  check(andHeld(eight, undefined) === 30, 31);
  check(unknownBranch([], true, 1) === 31, 32);
  check(unknownBranch(eight, true, 1) === 32, 33);
  check(unknownBranch([], false, undefined) === 31, 34);
  check(satisfiedCast([]) === 33, 35);
  check(satisfiedCast(eight) === 5, 36);
  check(intoPlaces([], [{ v: 0 }], 0) === 1111111, 37);
  check(intoPlaces(eight, [{ v: 0 }], 0) === 2222222, 38);
  check(zeroAnd([]) === 15, 39);
  check(zeroAnd([0, 0, 0, 0, 0, 0]) === 20, 40);
  check(ownAnd([]) === 32, 41);
  check(ownAnd(eight) === 2, 42);
  check(neverChains([], 0, true) === 101, 43);
  check(neverChains([{ x: 4 }], 0, true) === 0, 44);
  return failed;
}
