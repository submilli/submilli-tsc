// result: 0
// Row `missing-value` (INT-141, D-781): a read or a chain TypeScript
// narrows to `never` by a check of the same reference takes its own
// check's missing path (I-669), a `switch` on it too; a `let` with a written type and no
// initializer holds a read assigned to it, so `?.` and `??` on it test it
// (I-689); a widening cast carries its operand's missing value to a check
// (I-690), and a cast read at its type throws there.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function throwsMissing(f: () => void): boolean {
  try {
    f();
  } catch (e) {
    return e instanceof Error && e.name === "MissingValueError";
  }
  return false;
}
interface P {
  x: number;
}
interface Q extends P {
  y: number;
}
function nestedNullish(xs: number[]): number {
  return xs[0] ?? (xs[0] ?? 1);
}
function twiceChecked(xs: number[]): number {
  if (xs[0] === undefined && xs[0] === undefined) return 2;
  return 0;
}
function chainTwice(xs: P[], i: number): boolean {
  return xs[i]?.x === undefined && (xs[i]?.x ?? 7) === 7;
}
function localChainTwice(xs: P[], i: number): boolean {
  const v = xs[i];
  return v?.x === undefined && (v?.x ?? 7) === 7;
}
function switchedNever(xs: number[], i: number): number {
  if (xs[i] === undefined) {
    switch (xs[i]) {
      case 1:
        return 1;
      case undefined:
        return 13;
      default:
        return 35;
    }
  }
  return 0;
}
function switchedNeverDefault(ps: P[]): number {
  if (ps[0] === undefined) {
    switch (ps[0]) {
      default:
        return 34;
    }
  }
  return 0;
}
function assignedChain(xs: P[]): boolean {
  let a: P;
  a = xs[5];
  return a?.x === undefined;
}
function assignedNullish(xs: P[], d: P): number {
  let a: P;
  a = xs[5];
  return (a ?? d).x;
}
function castCompared(xs: Q[]): boolean {
  return (xs[3] as P) === undefined;
}
function castChain(xs: Q[]): boolean {
  return (xs[3] as P)?.x === undefined;
}
function castNullish(xs: Q[]): number {
  return ((xs[3] as P) ?? { x: 4 }).x;
}
function castRead(xs: Q[]): number {
  return (xs[3] as P).x;
}
function main(): number {
  check(nestedNullish([]) === 1, "a read narrowed to never under ??");
  check(nestedNullish([3]) === 3, "a read narrowed to never under ??, present");
  check(twiceChecked([]) === 2, "a read narrowed to never under &&");
  check(chainTwice([], 5), "a chain narrowed to never");
  check(localChainTwice([], 5), "a local's chain narrowed to never");
  check(switchedNever([], 0) === 13, "a switch on a read narrowed to never");
  check(switchedNeverDefault([]) === 34, "a switch with only a default on a read narrowed to never");
  check(assignedChain([]), "?. of a local written only by assignment");
  check(assignedNullish([], { x: 4 }) === 4, "?? of a local written only by assignment");
  check(assignedNullish([{ x: 1 }, { x: 1 }, { x: 1 }, { x: 1 }, { x: 1 }, { x: 6 }], { x: 4 }) === 6, "?? of a local written only by assignment, present");
  check(castCompared([]), "a widening cast at ===");
  check(castChain([]), "a widening cast at ?.");
  check(castNullish([]) === 4, "a widening cast at ??");
  check(throwsMissing(() => { console.log(castRead([])); }), "a widening cast read at its type");
  check(castRead([{ x: 1, y: 1 }, { x: 1, y: 1 }, { x: 1, y: 1 }, { x: 9, y: 1 }]) === 9, "a widening cast present");
  return failures;
}
