// result: 0
// `new this(…)` run on a subclass whose constructor has an optional
// parameter before a rest (I-432): the base's arguments bind to the
// subclass's parameters as JavaScript's call binds them, the optional one
// taking the second argument and the rest the others; a generic subclass
// the same.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class B<T> {
  n: number;
  constructor(
    public v: T,
    ...rest: number[]
  ) {
    this.n = rest.length;
  }
  static fixed(): B<number> {
    return new this(1, 1, 2);
  }
}
class S extends B<number> {
  constructor(v: number, a?: number, ...more: number[]) {
    super(v, ...more);
    this.n = this.n * 10 + (a ?? 0);
  }
}
class G<X> extends B<X> {
  constructor(v: X, a?: number, ...more: number[]) {
    super(v, ...more);
    this.n = this.n * 100 + (a ?? 0);
  }
}
function main(): number {
  const s = S.fixed();
  check(s instanceof S && s.n === 11 && s.v === 1, 1);
  const g = G.fixed();
  check(g.n === 101 && g.v === 1, 2);
  check(B.fixed().n === 2, 3);
  return failed;
}
