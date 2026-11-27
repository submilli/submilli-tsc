// result: 0
// A call through `super` by a key that is no literal, the key evaluated
// first (INT-075, I-403), of an instance's method and of a static; and
// `new this(...)` in a static member run on a generic subclass (I-421),
// constructed at the type arguments its base's decide through `extends`
// (D-499), one it names nowhere `unknown`, through a class between too,
// with arguments, of a constructor of fewer parameters and of a rest
// parameter (review round 1). (Each test is
// held in a `let`, which TypeScript does not narrow the value through.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
function key<T extends string>(k: T): T {
  log += "k";
  return k;
}
class A {
  m(): number {
    return 1;
  }
  static s(): number {
    return 2;
  }
}
class B extends A {
  override m(): number {
    return super[key("m")]() + 10;
  }
  static t(): number {
    return super[key("s")]() + 20;
  }
}
class Box<T> {
  v: T | undefined;
  constructor(v?: T) {
    this.v = v;
  }
  static empty(): Box<number> {
    return new this();
  }
  static of(x: number): Box<number> {
    return new this(x);
  }
  kind(): string {
    return "box";
  }
}
class G<U> extends Box<U> {
  override kind(): string {
    return "g";
  }
}
class H<X, Y> extends Box<Y> {
  xs: X[] = [];
  override kind(): string {
    return "h" + String(this.xs.length);
  }
}
class M<V> extends G<V> {
  override kind(): string {
    return "m";
  }
}
class Rest<T> {
  vs: T[];
  constructor(...vs: T[]) {
    this.vs = vs;
  }
  static of(a: number, b: number): Rest<number> {
    return new this(a, b);
  }
  static spread(xs: number[]): Rest<number> {
    return new this(...xs);
  }
}
class RG<U> extends Rest<U> {}
class RH<U> extends Rest<U> {
  constructor(...us: U[]) {
    super(...us);
  }
}
class K<W> extends Box<W> {
  constructor() {
    super();
  }
  override kind(): string {
    return "k";
  }
}
function main(): number {
  check(new B().m() === 11 && log === "k", 1);
  check(B.t() === 22 && log === "kk", 2);
  const g = G.empty();
  let isG = g instanceof G;
  check(isG && g.kind() === "g" && g.v === undefined, 3);
  const h = H.empty();
  let isH = h instanceof H;
  check(isH && h.kind() === "h0", 4);
  const m = M.empty();
  let isM = m instanceof M;
  check(isM && m.kind() === "m", 5);
  const o = G.of(3);
  let isO = o instanceof G;
  check(isO && o.v === 3, 6);
  const k = K.of(7);
  let isK = k instanceof K;
  check(isK && k.v === undefined && k.kind() === "k", 7);
  const rg = RG.of(1, 2);
  let isRG = rg instanceof RG;
  check(isRG && rg.vs.join(",") === "1,2" && RH.spread([3, 4, 5]).vs.length === 3, 8);
  return failed;
}
