// result: 0
// Type guards (INT-036): a function's, a generic one's, a nested
// function's and a closure's, written or inferred by TypeScript, each
// called, held as a value and passed to a method that takes a function;
// and the global scope's `Array.isArray`. The reads a guard narrows are
// the checker's.
type Point = { x: unknown; y: unknown };
function isNum(x: number | string): x is number {
  return typeof x === "number";
}
function isOne(x: number) {
  return x === 1;
}
function defined<T>(x: T | undefined): x is T & ({} | null) {
  return x !== undefined;
}
function isPoint(v: unknown): v is Point {
  return typeof v === "object" && v !== null && "x" in v && "y" in v;
}
function pick(i: number): number | string {
  return i > 0 ? i : "none";
}
function size(v: unknown): number {
  if (Array.isArray(v)) { return v.length; }
  if (isPoint(v)) { return v.x === 1 && v.y === 2 ? 3 : 0; }
  return -1;
}
function main(): number {
  const v = pick(2);
  if (!isNum(v)) { return 1; }
  if (v + 1 !== 3) { return 2; }
  const w = pick(0);
  if (isNum(w)) { return 3; }
  if (w.length !== 4) { return 4; }
  const o: string | undefined = pick(0) === "none" ? "x" : undefined;
  if (!defined(o)) { return 5; }
  if (o.length !== 1) { return 6; }
  if (!isOne(1) || isOne(2)) { return 7; }
  const xs: (number | string)[] = [1, "a", 2];
  if (xs.filter(isNum).length !== 2) { return 8; }
  const isText = (x: number | string): x is string => typeof x === "string";
  if (xs.filter(isText).length !== 1) { return 9; }
  const isTwo = (x: number | string) => x === 2;
  if (xs.findIndex(isTwo) !== 2) { return 10; }
  if (!Array.isArray(xs)) { return 11; }
  const either: number | number[] = pick(1) === 1 ? [4, 5] : 0;
  if (Array.isArray(either)) {
    if (either.length !== 2) { return 12; }
  } else {
    return 13;
  }
  function inner(x: unknown): x is string {
    return typeof x === "string";
  }
  const z: unknown = "abc";
  if (inner(z)) {
    if (z.length !== 3) { return 14; }
  } else {
    return 15;
  }
  const held: (x: number | string) => x is number = isNum;
  if (!held(1) || held("a")) { return 16; }
  if (size([1, 2, 3]) !== 3 || size({ x: 1, y: 2 }) !== 3 || size("s") !== -1) { return 17; }
  let count = 0;
  let i = 0;
  while (i < xs.length) {
    const x = xs[i];
    count = count + (isText(x) && x.length === 1 ? 1 : 0);
    i = i + 1;
  }
  if (count !== 1) { return 18; }
  if (!xs.every((x): x is number | string => x !== undefined)) { return 19; }
  return 0;
}
