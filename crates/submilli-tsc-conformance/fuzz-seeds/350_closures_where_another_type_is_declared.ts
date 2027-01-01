// result: 0
// A closure where another function type is declared: a result where
// `void` is, fewer parameters than the place has, and closures in an
// object and a tuple (INT-021).
function run(f: () => void): number {
  f();
  return 1;
}
function main(): number {
  let hits = 0;
  const read = (): number => hits;
  const f: () => void = () => 1;
  f();
  if (run(() => { hits = hits + 1; }) !== 1 || read() !== 1) return 1;
  if (run(() => hits++) !== 1 || read() !== 2) return 2;
  const g: (a: number, b: string) => number | string = (a) => a;
  if (g(3, "x") !== 3) return 3;
  const h = (xs: number[]): number[] => xs;
  const arr = [1, 2];
  if (h(arr) !== arr) return 4;
  const o = { f: (n: number): number => n + 1, g: function (n: number): number { return n * 2; } };
  if (o.f(1) !== 2 || o.g(2) !== 4) return 5;
  const t: [() => number, (s: string) => string] = [() => 1, (s) => s + s];
  if (t[0]() !== 1 || t[1]("a") !== "aa") return 6;
  return 0;
}
