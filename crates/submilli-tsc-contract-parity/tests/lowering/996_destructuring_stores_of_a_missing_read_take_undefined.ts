// result: 0
// A destructuring store of a read that may find no value into a place
// TypeScript narrows by it takes `undefined` (INT-144, I-691, I-698,
// I-705): an array pattern's and an object pattern's (index signature)
// element into a module-level binding, a parameter, a field, an element,
// a captured local, a nested pattern (by an index, a name or a computed
// key), a shorthand member with or without a default, a parameter's
// pattern, a nested pattern under a default, a `for…of` head's pattern, a
// property or an element TypeScript narrows nothing of, a shorthand
// member's default in a pattern under a rest, a binding element of a
// module-level or a captured local;
// present elements are stored as they are, a tuple's required element
// and an element with a default unchanged.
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
let G_array: number | undefined = 0;
let G_object: number | undefined = 0;
let G_nested: number | undefined = 0;
let G_second: number | undefined = 0;
let G_shorthandDefault: number | undefined = 0;
let G_shorthand: number | undefined = 0;
let G_computed: number | undefined = 0;
let G_namedNested: number | undefined = 0;
let G_computedNested: number | undefined = 0;
let G_nestedDefault: number | undefined = 0;
let G_forOf: number | undefined = 0;
let G_tuple: number | undefined = 0;
let G_defaulted: number | undefined = 0;
class Holder {
  v: number | undefined = 0;
}
function arrayInto(xs: number[]): number {
  [G_array] = xs;
  return G_array === undefined ? 1 : G_array;
}
function objectInto(r: Record<string, number>): number {
  ({ k: G_object } = r);
  return G_object === undefined ? 2 : G_object;
}
function parameterInto(xs: number[], p: number | undefined): number {
  [p] = xs;
  return p ?? 3;
}
function fieldInto(xs: number[], h: Holder): number {
  [h.v] = xs;
  return h.v ?? 4;
}
function capturedInto(xs: number[]): number {
  let c: number | undefined = 0;
  const read = (): number | undefined => c;
  [c] = xs;
  return read() ?? 5;
}
function nestedInto(xss: number[][]): number {
  let got = 0;
  [[G_nested]] = [xss[0] ?? []];
  got = G_nested ?? 6;
  return got;
}
function elementInto(xs: number[], a: (number | undefined)[]): number {
  [a[0]] = xs;
  return a[0] ?? 8;
}
function secondInto(xs: number[]): number {
  [, G_second] = xs;
  return G_second ?? 9;
}
function shorthandDefault(o: { G_shorthandDefault?: number }, xs: number[]): number {
  ({ G_shorthandDefault = xs[5] } = o);
  return G_shorthandDefault ?? 10;
}
function patternParameter({ a }: { a?: number }, xs: number[]): number {
  a = xs[5];
  return a ?? 11;
}
function literalDefault(xs: number[], { a }: { a: number | undefined } = { a: xs[5] }): number {
  return a ?? 24;
}
// (PRF-020, D-933) `xs` is declared at the pattern's element type: a mutable
// array of `number` held at `(number | undefined)[]` is rejected
// (`array-invariance`).
function patternParameterStore(xs: (number | undefined)[], [p]: (number | undefined)[] = xs): number {
  return p ?? 12;
}
function localShorthandDefault(xs: number[], o: { v?: number }): number {
  let v: number | undefined = 0;
  ({ v = xs[5] } = o);
  return v ?? 26;
}
function shorthandInto(r: Record<string, number>): number {
  ({ G_shorthand } = r);
  return G_shorthand ?? 27;
}
function localShorthand(r: Record<string, number>): number {
  let q: number | undefined;
  ({ q } = r);
  return q ?? 28;
}
function computedInto(r: Record<string, number>, k: string): number {
  ({ [k]: G_computed } = r);
  return G_computed ?? 29;
}
function namedNested(o: { a: number[] }): number {
  ({ a: [G_namedNested] } = o);
  return G_namedNested ?? 30;
}
function computedNested(r: Record<string, number[]>, k: string): number {
  ({ [k]: [G_computedNested] } = r);
  return G_computedNested ?? 31;
}
function nestedDefault(o: { a?: number[] }, xs: number[]): number {
  ({ a: [G_nestedDefault] = xs } = o);
  return G_nestedDefault ?? 32;
}
function nestedDefaultLocal(o: { a?: number[] }, xs: number[]): number {
  let q: number | undefined = 0;
  ({ a: [q] = xs } = o);
  return q ?? 33;
}
function forOfInto(xss: number[][]): number {
  let sum = 0;
  for ([G_forOf] of xss) {
    sum += G_forOf ?? 34;
  }
  return sum;
}
function forOfLocal(rs: Record<string, number>[]): number {
  let sum = 0;
  let q: number | undefined = 0;
  for ({ k: q } of rs) {
    sum += q ?? 35;
  }
  return sum;
}
function getHolder(h: Holder): Holder {
  return h;
}
function unnarrowedElement(xs: number[], a: (number | undefined)[]): number {
  let i = 1;
  i = 0;
  [a[i]] = xs;
  return a[0] ?? 49;
}
function unnarrowedDefault(o: { v?: number }, xs: number[], h: Holder): number {
  ({ v: getHolder(h).v = xs[5] } = o);
  return h.v ?? 50;
}
function tupleElement(t: [number, number]): number {
  [G_tuple] = t;
  return G_tuple + 1;
}
function defaulted(xs: number[]): number {
  [G_defaulted = 13] = xs;
  return G_defaulted + 1;
}
function restShorthand(os: { G?: number }[], xs: number[]): number {
  [...[{ G = xs[5] }]] = os;
  return G ?? 9;
}
// (PRF-020, D-933) the sources are declared at the patterns' types: a
// mutable index signature or array of `number` held at one of
// `number | undefined` is rejected (`index-variance`, `array-invariance`).
const BR: Record<string, number | undefined> = { k: 3 };
const BXS: (number | undefined)[] = [];
let { k: boundK }: Record<string, number | undefined> = BR;
let { z: boundZ }: Record<string, number | undefined> = BR;
let [boundFirst]: (number | undefined)[] = BXS;
function boundPlaces(r: Record<string, number | undefined>): number {
  let { k: a }: Record<string, number | undefined> = r;
  const g = (): number => 1;
  return (boundK ?? 7) * 1000 + (boundZ ?? 7) * 100 + (boundFirst ?? 7) * 10 + (a ?? 6) + g() - 1;
}
function main(): number {
  check(arrayInto([]) === 1, 1);
  check(arrayInto([7]) === 7, 2);
  check(objectInto({}) === 2, 3);
  check(objectInto({ k: 5 }) === 5, 4);
  check(parameterInto([], 0) === 3, 5);
  check(parameterInto([8], 0) === 8, 6);
  check(fieldInto([], new Holder()) === 4, 7);
  check(capturedInto([]) === 5, 8);
  check(capturedInto([2]) === 2, 9);
  check(nestedInto([]) === 6, 10);
  check(nestedInto([[4]]) === 4, 11);
  check(elementInto([], [1]) === 8, 12);
  check(secondInto([1]) === 9, 13);
  check(secondInto([1, 2]) === 2, 14);
  check(shorthandDefault({}, []) === 10, 15);
  check(shorthandDefault({ G_shorthandDefault: 3 }, []) === 3, 16);
  check(patternParameter({}, []) === 11, 17);
  check(patternParameter({ a: 1 }, [0, 0, 0, 0, 0, 2]) === 2, 23);
  check(literalDefault([]) === 24, 24);
  check(literalDefault([0, 0, 0, 0, 0, 3]) === 3, 25);
  check(patternParameterStore([]) === 12, 18);
  check(patternParameterStore([6]) === 6, 19);
  check(tupleElement([1, 2]) === 2, 20);
  check(defaulted([]) === 14, 21);
  check(defaulted([1]) === 2, 22);
  check(localShorthandDefault([1], {}) === 26, 26);
  check(localShorthandDefault([], { v: 2 }) === 2, 27);
  check(shorthandInto({}) === 27, 28);
  check(shorthandInto({ G_shorthand: 3 }) === 3, 29);
  check(localShorthand({}) === 28, 30);
  check(computedInto({}, "a") === 29, 31);
  check(computedInto({ a: 4 }, "a") === 4, 32);
  check(namedNested({ a: [] }) === 30, 33);
  check(computedNested({ a: [] }, "a") === 31, 34);
  check(computedNested({ a: [5] }, "a") === 5, 35);
  const holder = new Holder();
  check(fieldInto([6], holder) === 6 && holder.v === 6, 36);
  check(elementInto([7], [1]) === 7, 37);
  check(localShorthand({ q: 8 }) === 8, 38);
  check(namedNested({ a: [9] }) === 9, 39);
  check(localShorthandDefault([0, 0, 0, 0, 0, 7], {}) === 7, 40);
  check(nestedDefault({}, []) === 32, 41);
  check(nestedDefault({}, [2]) === 2, 42);
  check(nestedDefault({ a: [] }, [2]) === 32, 43);
  check(nestedDefault({ a: [3] }, []) === 3, 44);
  check(nestedDefaultLocal({}, []) === 33, 45);
  check(nestedDefaultLocal({ a: [4] }, []) === 4, 46);
  check(forOfInto([[], [1]]) === 35, 47);
  check(forOfLocal([{}, { k: 2 }]) === 37, 48);
  check(unnarrowedElement([], [1]) === 49, 49);
  check(unnarrowedElement([4], [1]) === 4, 50);
  check(unnarrowedDefault({}, [], new Holder()) === 50, 51);
  check(unnarrowedDefault({}, [0, 0, 0, 0, 0, 5], new Holder()) === 5, 52);
  check(unnarrowedDefault({ v: 6 }, [], new Holder()) === 6, 53);
  check(restShorthand([{}], []) === 9 && G === undefined, 54);
  check(restShorthand([{}], [0, 0, 0, 0, 0, 4]) === 4, 55);
  check(restShorthand([{ G: 2 }], []) === 2, 56);
  check(boundPlaces({}) === 3776, 57);
  check(boundPlaces({ k: 2 }) === 3772, 58);
  return failed;
}
