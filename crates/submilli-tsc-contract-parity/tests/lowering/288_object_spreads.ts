// result: 0
// A spread of a value of `object`, or of `{}`, into an object literal
// (INT-032): TypeScript's spread type names no field, and every own
// enumerable field is copied at run time; a string's or an array's indices
// are copied, a number copies nothing.
function copy(o: object) { return { z: 1, ...o }; }
function loose(e: {}) { return { ...e }; }
function maybe(o: object | undefined) { return { ...o }; }
function main(): number {
  if (Object.keys(copy({ a: 1, z: 2 })).length !== 2) return 1;
  if (Object.keys(copy([1, 2])).length !== 3) return 2;
  if (Object.keys(loose("ab")).length !== 2) return 3;
  if (Object.keys(loose(5)).length !== 0) return 4;
  if (Object.keys(maybe(undefined)).length !== 0) return 5;
  if (Object.keys(maybe({ q: 1 })).length !== 1) return 6;
  return 0;
}
