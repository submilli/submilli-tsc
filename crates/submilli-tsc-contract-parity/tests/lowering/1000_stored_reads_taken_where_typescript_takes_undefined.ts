// result: 0
// console: undefined
// console: undefined
// console: 5
// A read that may find no value stored into a place TypeScript narrows,
// then used where TypeScript takes it as `T | undefined` (an argument of
// such a parameter, a template, a string's `+`, a store into another such
// place, an auto-typed `let`, a `case` label), takes the missing value as
// `undefined`; a store into another place is followed to its reads; a
// read narrowed to `never` there is the place's read (INT-145).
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
let H: number | undefined = 0;
let K: number | undefined = 0;
function show(v: unknown): void {
  console.log(v);
}
function maybe(v: number | undefined): number {
  return v ?? 7;
}
function isMissing(v: unknown): number {
  return v === undefined ? 21 : 0;
}
function argument(xs: number[]): number {
  G = xs[5];
  show(G);
  return maybe(G) + isMissing(G);
}
function template(xs: number[]): string {
  G = xs[5];
  return `v=${G}`;
}
function plus(xs: number[]): string {
  G = xs[5];
  let s = "s";
  s += G;
  return ("v=" + G) + s;
}
function copied(xs: number[]): number {
  G = xs[5];
  H = G;
  K = H;
  return (H ?? 3) + (K ?? 4);
}
function overwritten(xs: number[]): number {
  G = xs[5];
  H = G;
  H = 2;
  return H + 1;
}
function member(xs: number[]): number {
  const o: { v: number | undefined } = { v: 0 };
  G = xs[5];
  o.v = G;
  return o.v ?? 6;
}
function autoTyped(xs: number[]): number {
  G = xs[5];
  let v;
  v = G;
  return v ?? 4;
}
function label(xs: number[], n: number | undefined): number {
  G = xs[5];
  switch (n) {
    case G:
      return 1;
    default:
      return 8;
  }
}
function neverRead(xs: number[]): number {
  G = xs[5];
  if (G === undefined) {
    show(G);
    switch (G) {
      case undefined:
        return G ?? 9;
      default:
        return 2;
    }
  }
  return 0;
}
function neverComma(xs: number[]): number {
  G = xs[5];
  if (G === undefined) {
    return isMissing((K = 1, G));
  }
  return 0;
}
function tag(parts: readonly string[], v: unknown): number {
  return v === undefined ? parts.length + 20 : 0;
}
function tagged(xs: number[]): number {
  G = xs[5];
  return tag`a${G}b`;
}
function neverCast(xs: number[]): number {
  G = xs[5];
  if (G === undefined) {
    return (G as number) ?? 30;
  }
  return 0;
}
function neverCastTemplate(xs: number[]): number {
  G = xs[5];
  if (G === undefined) {
    return `${G as number}`.length + ((G as string) ?? "abc").length;
  }
  return 0;
}
function neverReadCast(xs: number[]): number {
  if (xs[0] === undefined) {
    return (xs[0] as number) ?? 31;
  }
  return 0;
}
class A {
  m(v: unknown): number {
    return v === undefined ? 40 : 0;
  }
}
class B {
  m(v: unknown): number {
    return v === undefined ? 41 : 1;
  }
}
function dispatched(xs: number[], o: A | B): number {
  G = xs[5];
  return o.m(G);
}
function invoked(xs: number[]): number {
  G = xs[5];
  return ((p: unknown = G): number => (p === undefined ? 42 : 0))();
}
// A stored read as a `switch`'s discriminant whose label is no literal,
// held for the label's comparison (`#switch_n`).
function heldDiscriminant(xs: number[], k: number): number {
  G = xs[5];
  switch (G) {
    case k:
      return 1;
    case 2:
      return 4;
    default:
      return 43;
  }
}
// `+` beside a union of string literals, a string by TypeScript's own
// criterion.
function plusUnion(xs: number[], s: "a" | "b"): string {
  G = xs[5];
  return s + G;
}
class Field {
  f: unknown = (G = [1][3], G);
}
function main(): number {
  check(argument([]) === 28, 1);
  check(template([]) === "v=undefined", 2);
  check(plus([]) === "v=undefinedsundefined", 3);
  check(copied([]) === 7, 4);
  check(overwritten([]) === 3, 5);
  check(member([]) === 6, 6);
  check(autoTyped([]) === 4, 7);
  check(label([], undefined) === 1, 8);
  check(label([], 3) === 8, 12);
  check(neverRead([]) === 9, 9);
  check(argument([0, 0, 0, 0, 0, 5]) === 5, 10);
  check(copied([0, 0, 0, 0, 0, 5]) === 10, 11);
  check(neverComma([]) === 21, 13);
  check(neverComma([0, 0, 0, 0, 0, 5]) === 0, 14);
  check(tagged([]) === 22, 15);
  check(tagged([0, 0, 0, 0, 0, 5]) === 0, 16);
  check(neverCast([]) === 30, 17);
  check(neverCast([0, 0, 0, 0, 0, 5]) === 0, 18);
  check(neverCastTemplate([]) === 12, 19);
  check(neverReadCast([]) === 31, 20);
  check(neverReadCast([4]) === 0, 21);
  check(template([0, 0, 0, 0, 0, 5]) === "v=5", 22);
  check(plus([0, 0, 0, 0, 0, 5]) === "v=5s5", 23);
  check(member([0, 0, 0, 0, 0, 5]) === 5, 24);
  check(autoTyped([0, 0, 0, 0, 0, 5]) === 5, 25);
  check(label([0, 0, 0, 0, 0, 5], 5) === 1, 26);
  check(label([0, 0, 0, 0, 0, 5], undefined) === 8, 27);
  check(dispatched([], new A()) === 40, 28);
  check(dispatched([], new B()) === 41, 29);
  check(dispatched([0, 0, 0, 0, 0, 5], new B()) === 1, 30);
  check(invoked([]) === 42, 31);
  check(invoked([0, 0, 0, 0, 0, 5]) === 0, 32);
  check(new Field().f === undefined, 33);
  check(heldDiscriminant([], 3) === 43, 34);
  check(heldDiscriminant([0, 0, 0, 0, 0, 3], 3) === 1, 35);
  check(heldDiscriminant([0, 0, 0, 0, 0, 2], 3) === 4, 36);
  check(plusUnion([], "a") === "aundefined", 37);
  check(plusUnion([0, 0, 0, 0, 0, 5], "b") === "b5", 38);
  return failed;
}
