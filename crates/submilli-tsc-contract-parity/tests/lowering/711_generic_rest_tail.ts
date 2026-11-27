// result: 0
// In a type parameter's scope, spreads of tuples of required elements
// that fill the fixed parameters, then the spread of a value of the rest's
// type `T` (INT-081, I-250, D-479): the fixed parameters take the tuples'
// elements and the rest a copy of the value's, each spread evaluated once
// in order; of a closure of a rest parameter, an array's or a tuple's,
// and of a generic function in its caller's scope.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {
  const pair: [number, number] = [1, 2];
  return f(...L("p", pair), ...L("x", xs));
}
function i<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {
  const one: [number] = [1];
  return f(5, ...one, ...xs);
}
function m<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {
  const pair: [number, number] = [1, 2];
  return f(...pair, ...xs) + xs.length;
}
function inner<T extends unknown[]>(a: number, ...r: T): number { return a + r.length; }
function outer<T extends unknown[]>(...xs: T): number {
  const one: [number] = [2];
  return inner(...one, ...xs);
}
function main(): number {
  if (h((a: number, b: number, ...ys: number[]) => a + b + ys.length, [5, 6, 7]) !== 6) return 1;
  if (logged() !== "px") return 2;
  if (i((a: number, b: number, ...ys: number[]) => a * 10 + b + ys.length, [9]) !== 52) return 3;
  if (h<[number, number]>((a: number, b: number, ...zs: [number, number]) => a + b + zs[0] + zs[1], [5, 6]) !== 14) return 4;
  if (m((a: number, b: number, ...ys: number[]) => { ys.push(1); return ys.length; }, [7]) !== 3) return 5;
  if (outer("a", true) !== 4) return 6;
  return 0;
}
