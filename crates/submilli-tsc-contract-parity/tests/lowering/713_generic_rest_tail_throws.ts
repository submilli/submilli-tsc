// throws: TypeError: px3
// A failing run after the tail of the arguments into a rest parameter `T`
// (INT-081, I-250, D-479): the spreads in order, then the throw.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {
  const pair: [number, number] = [1, 2];
  return f(...L("p", pair), ...L("x", xs));
}
function main(): number {
  const r = h((a: number, b: number, ...ys: number[]) => ys.length, [5, 6, 7]);
  throw new TypeError(logged() + String(r));
}
