// result: 0
// A closure with a parameter declared with a type beside one that is not
// (a default makes the closure context-sensitive), held at a contextual
// signature: its reads of the annotated parameter are of the type it is
// declared with (INT-046, D-313), at a variable's type, as an argument of
// a script function and of `forEach`, `filter`, `map` and `reduce`, a
// function expression, a parameter declared optional, one the closure
// narrows, and one a closure inside captures, narrowed at the read beside
// it and not in the inner closure.
function apply(f: (x: number, i?: number) => number): number {
  return f(1);
}
function main(): number {
  const f: (x: number, i?: number) => number = (x: number, i = 5): number => x + i;
  if (f(1) !== 6 || f(1, 2) !== 3) {
    return 1;
  }
  if (apply((x: number, i = 5): number => x * i) !== 5) {
    return 2;
  }
  const xs = [4, 0, 9];
  let s = 0;
  xs.forEach((x, i: number) => {
    s = s + x * i;
  });
  if (s !== 18) {
    return 3;
  }
  const kept = xs.filter((x: number, i = 0): boolean => x > i);
  if (kept.length !== 2 || kept[0] !== 4 || kept[1] !== 9) {
    return 4;
  }
  const moved = xs.map((x: number, i = 0): number => x + i);
  if (moved[0] !== 4 || moved[1] !== 1 || moved[2] !== 11) {
    return 5;
  }
  const total = xs.reduce((a: number, x, i: number) => a + x + i, 0);
  if (total !== 16) {
    return 6;
  }
  const g: (x: number, i?: number) => number = function (x: number, i = 2): number {
    return x - i;
  };
  if (g(7) !== 5) {
    return 7;
  }
  const h: (x?: number, i?: number) => number = (x?: number, i = 1) =>
    (x === undefined ? 10 : x) + i;
  if (h() !== 11 || h(2) !== 3) {
    return 8;
  }
  const n: (x: number | string, i?: number) => number = (x: number | string, i = 1) =>
    typeof x === "string" ? x.length + i : x * i;
  if (n("ab") !== 3 || n(4, 3) !== 12) {
    return 9;
  }
  const c: (x: number | undefined, i?: number) => number = (x: number | undefined, i = 1) => {
    const g = (): number => (x ?? 0) + i;
    if (x === undefined) {
      return g();
    }
    return x + g();
  };
  if (c(2) !== 5 || c(undefined) !== 1) {
    return 10;
  }
  return 0;
}
