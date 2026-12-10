// result: 0
// A read that may find no value stored into a place TypeScript narrows,
// then discarded, tested or deleted, runs as JavaScript (INT-144, I-692,
// I-701, I-702, I-706): under `void`, as a statement, `instanceof`'s
// operand, an effect before a value, a store under a comma or `void`, a `?.`
// chain whose value is discarded, `delete`'s operand, a `for`'s
// expression initializer or incrementor, a comma's left operand of an
// effect.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class K {
  v: number = 7;
}
let G: number | undefined = 0;
let O: K | undefined = new K();
let L: number[] | undefined = [];
let effects = 0;
function effect(): number {
  effects += 1;
  return effects;
}
function voided(xs: number[]): number {
  G = xs[5];
  void G;
  return 1;
}
function statement(xs: number[]): number {
  G = xs[5];
  G;
  return 2;
}
function instance(ks: K[]): number {
  O = ks[5];
  return O instanceof K ? O.v : 70;
}
function effectThen(xs: number[]): number {
  G = xs[5];
  const r = (effect(), G) ?? 21;
  return r;
}
function storedUnderComma(xs: number[]): number {
  (G = xs[5]), 0;
  return G ?? 11;
}
function storedUnderVoid(xs: number[]): number {
  void (G = xs[5]);
  return G ?? 12;
}
function storedThenValue(xs: number[]): number {
  const r = ((G = xs[5]), 2);
  return r + (G ?? 1);
}
function chained(xss: number[][]): number {
  L = xss[5];
  L?.push(1);
  L?.indexOf(1);
  return L === undefined ? 4 : 0;
}
function localChain(xss: number[][]): number {
  const v = xss[5];
  v?.indexOf(1);
  xss[6]?.indexOf(1);
  return 5;
}
function deleted(xs: number[], o: { a?: number }): number {
  o.a = xs[5];
  delete o.a;
  return o.a === undefined ? 6 : 0;
}
function incremented(xs: number[]): number {
  G = xs[5];
  let n = 0;
  for (let i = 0; i < 2; G) {
    i++;
    n++;
  }
  return (G ?? 10) + n;
}
function initialized(xs: number[]): number {
  G = xs[5];
  let n = 0;
  let i = 0;
  for (G; i < 2; i++) {
    n++;
  }
  return (G ?? 10) + n;
}
function effectLeft(xs: number[], c: boolean): number {
  G = xs[5];
  ((effect(), G), 0);
  (c ? G : effect(), 0);
  const r = ((effect(), G), 3);
  return r + (G ?? 10);
}
function main(): number {
  check(voided([]) === 1, 1);
  check(statement([]) === 2, 2);
  check(instance([]) === 70, 4);
  check(instance([new K()]) === 70, 5);
  check(effectThen([]) === 21, 6);
  check(effectThen([0, 1, 2, 3, 4, 9]) === 9, 7);
  check(chained([]) === 4, 8);
  check(localChain([]) === 5, 9);
  check(deleted([], {}) === 6, 10);
  check(storedUnderComma([]) === 11, 11);
  check(storedUnderVoid([]) === 12, 12);
  check(storedThenValue([]) === 3, 13);
  check(storedThenValue([0, 0, 0, 0, 0, 4]) === 6, 14);
  // The same with the value present.
  const six = [0, 0, 0, 0, 0, 3];
  check(voided(six) === 1 && G === 3, 15);
  check(statement(six) === 2 && G === 3, 16);
  check(instance([0, 1, 2, 3, 4, 5].map(() => new K())) === 7, 17);
  const lists = [[], [], [], [], [], [2]];
  check(chained(lists) === 0 && lists[5].length === 2, 18);
  check(localChain(lists) === 5, 19);
  const o: { a?: number } = {};
  check(deleted(six, o) === 6 && !("a" in o), 20);
  check(storedUnderComma(six) === 3, 21);
  check(storedUnderVoid(six) === 3, 22);
  check(incremented([]) === 12, 23);
  check(incremented(six) === 5, 24);
  check(initialized([]) === 12, 25);
  check(initialized(six) === 5, 26);
  check(effectLeft([], true) === 13, 27);
  check(effectLeft(six, false) === 6, 28);
  return failed;
}
