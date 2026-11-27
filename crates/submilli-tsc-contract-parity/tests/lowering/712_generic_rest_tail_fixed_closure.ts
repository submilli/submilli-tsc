// result: 0
// The tail of the arguments after a tuple's spread (INT-081, I-250,
// D-479) into a rest parameter `T` instantiated with a tuple, of a closure
// of fixed parameters: the bound's rest parameter takes the closure, whose
// adapter the back end does not convert (SUB-1828).
function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {
  const pair: [number, number] = [1, 2];
  return f(...pair, ...xs);
}
function main(): number {
  return h<[number, number]>((a: number, b: number, c: number, d: number) => a + b + c + d, [5, 6]) === 14 ? 0 : 1;
}
