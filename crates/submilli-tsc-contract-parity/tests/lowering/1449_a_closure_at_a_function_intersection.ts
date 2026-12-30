// result: 16 10
// A closure at an intersection of a function type and an object type of
// optional fields that the program tests alone too (INT-446, I-275, SUB-2455,
// row `closure-at-function-intersection`): the back end's test of the
// intersection takes it since `submilli-engine` 0.6.8.
type Part = { tag?: 1 };
type Tagged = ((x: number) => number) & Part;
function f<F extends (x: number) => number>(o: { m: F; a: 1 } | { m: F & { tag?: 1 }; b: 2 }): number {
  return o.m(9);
}
function g<G extends ((x: number) => number) & { tag?: 1 }>(o: { g: G; a: 1 } | { g: G; b: 2 }): number {
  return o.g(4);
}
function tests(x: Part | number): number {
  return typeof x === "number" ? x : 1;
}
function main(): string {
  const double: Tagged = (x: number): number => x * 2;
  tests({});
  const held: Record<string, Tagged> = { d: double };
  const d = held.d;
  return `${g({ g: double, a: 1 }) + g({ g: double, b: 2 })} ${d !== undefined ? d(5) : -1}`;
}
