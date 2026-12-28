// result: 0
// A parameter with a default that a closure reads, set to values no
// annotation states (PRF-111, I-881): each is what JavaScript's is.
class Box<T> {
  constructor(private v: T) {}
  static of(n: number) {
    return new Box(n);
  }
  get(): T {
    return this.v;
  }
}
class Base {
  v = 3;
  m() {
    return this.v + 1;
  }
}
class Below extends Base {}
function generic(p: number | undefined = 0): number {
  const g = (): number => p;
  p = Box.of(7).get();
  return g();
}
function inherited(b: Below, p: number | undefined = 0): number {
  const g = (): number => p;
  p = b.v;
  const first = g();
  p = b.m();
  return first * 10 + g();
}
function held(m: Map<string, number>, p: number | undefined = 0): number {
  const g = (): number => p;
  for (const [, x] of m) {
    p = x;
  }
  const o = { v: p };
  p = o.v + 1;
  const l = { n: { v: p } };
  p = l.n.v;
  return g();
}
function called(xs: number[], p: number | undefined = 0): number {
  const g = (): number => p;
  xs.forEach((x) => {
    p = x;
  });
  return g();
}
function main(): number {
  if (generic(5) !== 7 || generic() !== 7) return 1;
  if (inherited(new Below(), 5) !== 34) return 2;
  if (held(new Map([["a", 3]]), 5) !== 4 || held(new Map<string, number>()) !== 1) return 3;
  if (called([1, 2]) !== 2 || called([], 9) !== 9) return 4;
  return 0;
}
