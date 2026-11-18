// result: 0
// Closures over a `let` each keep their own, a closure a `let` holds is
// replaced, closures that return closures, closures in an array and in an
// object, a captured parameter that the closure and its frame write, and a
// parameter that shadows a captured name (INT-021).
type Counter = { inc: () => number; get: () => number };
function makeCounter(start: number): Counter {
  let n = start;
  return { inc: () => { n = n + 1; return n; }, get: () => n };
}
function compose(f: (x: number) => number, g: (x: number) => number): (x: number) => number {
  return (x) => f(g(x));
}
function main(): number {
  const c = makeCounter(5);
  c.inc();
  c.inc();
  if (c.get() !== 7) return 1;
  const d = makeCounter(0);
  if (d.get() !== 0 || c.get() !== 7) return 2;
  let f = (): number => 1;
  const first = f;
  f = () => 2;
  if (first() !== 1 || f() !== 2) return 3;
  const add = (a: number) => (b: number) => (c: number) => a + b + c;
  if (add(1)(2)(3) !== 6) return 4;
  const inc = (x: number): number => x + 1;
  const dbl = (x: number): number => x * 2;
  if (compose(inc, dbl)(3) !== 7 || compose(dbl, inc)(3) !== 8) return 5;
  const fs: ((n: number) => number)[] = [inc, dbl, (n) => n - 1];
  let acc = 1;
  let i = 0;
  while (i < fs.length) {
    acc = fs[i](acc);
    i = i + 1;
  }
  if (acc !== 3) return 6;
  const obj = () => ({ a: 1, b: "x" });
  if (obj().a !== 1 || obj().b !== "x") return 7;
  if (typeof inc !== "function") return 8;
  const same = inc;
  if (same !== inc) return 9;
  const param = (p: number): number => {
    p = p + 1;
    const bump = (): void => { p = p * 2; };
    bump();
    return p;
  };
  if (param(1) !== 4) return 10;
  const x = 1;
  const shadow = (x: number): number => {
    const inner = (): number => x;
    {
      const x = 100;
      if (x !== 100) return -1;
    }
    return inner();
  };
  if (shadow(5) !== 5 || x !== 1) return 11;
  return 0;
}
