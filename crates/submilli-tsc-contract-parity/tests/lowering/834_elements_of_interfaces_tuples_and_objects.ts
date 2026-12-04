// result: 0
// An interface of a number index signature beside an array, a tuple
// beside an object of its element's name, and a utility over a type
// parameter of their union: the arrays told apart by `Array.isArray`.
interface H { [n: number]: string }
function h(x: H | string[]): string { return x[0]; }
function t(x: [number] | { 0: number }): void { x[0] = 3; }
function rt(x: [number] | { 0: number }): number { return x[0]; }
function ro<T extends [number, string] | { 0: number }>(o: Readonly<T>): number { return o[0]; }
function main(): number {
  if (h(["a"]) !== "a") { return 1; }
  const hs: H = { 0: "b" };
  if (h(hs) !== "b") { return 2; }
  const tu: [number] = [1];
  t(tu); if (rt(tu) !== 3) { return 3; }
  const o = { 0: 2 };
  t(o); if (rt(o) !== 3) { return 4; }
  if (ro<[number, string]>([3, "s"]) !== 3) { return 5; }
  if (ro<{ 0: number }>({ 0: 8 }) !== 8) { return 6; }
  return 0;
}
