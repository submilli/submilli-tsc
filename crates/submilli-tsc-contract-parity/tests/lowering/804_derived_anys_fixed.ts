// result: 0
// The error-free forms of INT-099's programs with errors (I-481, I-485,
// I-490 to I-494): a `let` of `null` or `undefined` (TypeScript's evolving
// variable), a logical assignment of an evolving variable (`??=`, `||=`,
// `&&=`, whose target TypeScript types by its auto type), a destructuring
// assignment of evolving variables, a `for…of` over a declared one, a type
// written through `typeof` of a value, an evolving variable's object, a
// called closure of a default, a call through a union of a written
// function type and a closure.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const f = (x: number): number => x + 1;
let topLevel = null;
topLevel = 5;
const fromTop = { topLevel };
const v0 = f(1);
type T = typeof v0;
const nope = 2;
const called = ((x = nope) => x * 10)();
let maybe = undefined as (() => number) | undefined;
function main(): number {
  check(fromTop.topLevel === 5, 1);
  let a = null;
  check(a === null, 2);
  a = f(2);
  const oa = { a };
  check(oa.a === 3, 3);
  let b = undefined;
  const before = { b };
  b = "x";
  check(before.b === undefined && b === "x", 4);
  let c;
  c ??= f(3);
  c ??= 100;
  check(c === 4, 5);
  let d;
  d ||= 7;
  check(d === 7, 6);
  let e;
  e = 0;
  e &&= 9;
  check(e === 0, 7);
  e = 2;
  e &&= 9;
  check(e === 9, 8);
  let g;
  let h;
  [g, h] = [f(4), "y"];
  check(g === 5 && h === "y", 9);
  let i;
  ({ i } = { i: f(5) });
  check(i === 6, 10);
  let j;
  let sum = 0;
  for (j of [f(6), f(7)]) {
    sum = sum + j;
  }
  check(sum === 15 && j === 8, 11);
  const w: T[] = [];
  w.push(3);
  const ow = { w };
  check(ow.w.length === 1 && ow.w[0] === 3, 12);
  let k;
  k = { m: f(8) };
  const ok = { k };
  check(ok.k.m === 9, 13);
  check(called === 20, 14);
  const x = (maybe ?? (() => [...[5]].length))();
  const ox = { x };
  check(ox.x === 1, 15);
  maybe = () => 4;
  check((maybe ?? (() => [...[5]].length))() === 4, 16);
  let l;
  l = () => [...[6, 7]];
  const ol = { r: l() };
  check(ol.r.length === 2, 17);
  return failed;
}
