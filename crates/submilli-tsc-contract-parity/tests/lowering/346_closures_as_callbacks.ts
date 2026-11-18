// result: 0
// Closures passed to generic functions of the script (the closure's own
// type flows into a parameter that names a type parameter), to a function
// that passes more arguments than the closure takes, and to methods of the
// global scope (INT-021).
function map2<T>(xs: T[], f: (x: T) => T): T[] {
  const out: T[] = [];
  let i = 0;
  while (i < xs.length) {
    out.push(f(xs[i]));
    i = i + 1;
  }
  return out;
}
function fold<T, A>(xs: T[], f: (acc: A, x: T) => A, init: A): A {
  let acc = init;
  let i = 0;
  while (i < xs.length) {
    acc = f(acc, xs[i]);
    i = i + 1;
  }
  return acc;
}
function apply2(f: (a: number, b: number) => number, a: number, b: number): number {
  return f(a, b);
}
function main(): number {
  const ys = map2([1, 2, 3], (x) => x * 2);
  if (ys[0] !== 2 || ys[2] !== 6) return 1;
  const ss = map2(["a", "b"], (s) => s + "!");
  if (ss[1] !== "b!") return 2;
  if (fold([1, 2, 3], (acc, x) => acc + x, 0) !== 6) return 3;
  if (fold(["a", "b"], (acc, s) => acc + s.length, 10) !== 12) return 4;
  if (apply2((a) => a + 1, 1, 2) !== 2) return 5;
  if (apply2(() => 7, 1, 2) !== 7) return 6;
  const xs = [3, 1, 2];
  let seen = 0;
  xs.forEach((x, i) => {
    seen = seen + x * (i + 1);
  });
  if (seen !== 3 + 2 + 6) return 7;
  if (!xs.some((x) => x > 2) || xs.every((x) => x > 1)) return 8;
  const big = xs.filter((x) => x > 1);
  if (big.length !== 2) return 9;
  xs.sort((a, b) => a - b);
  if (xs[0] !== 1 || xs[2] !== 3) return 10;
  if (xs.findIndex((x) => x > 1) !== 1) return 11;
  const found = xs.find((x) => x > 1);
  if (found !== 2) return 12;
  xs.forEach(function (x) {
    seen = seen - x;
  });
  if (seen !== 5) return 13;
  return 0;
}
