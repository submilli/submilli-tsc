// result: 2|1,5
// A built-in method that takes arguments, held at an object type and
// called as the field's function (I-271's program (b) through a field,
// found by INT-054's review, round 1): JavaScript runs `Array#push` on
// the array. The tree is the field's call with its receiver (and, in a
// dispatch or a call's `?.`, `CallClosure.receiver`); upstream's back end
// at `d9907470` threw `TypeError: Invalid method argument` (SUB-2452,
// fixed at `465e9495`).
type H = { push: (x: number) => number };
function main(): string {
  const xs: number[] = [1];
  const h: H = xs;
  return String(h.push(5)) + "|" + xs.join(",");
}
