// result: 0
// Inheritance's edges (INT-063): a constructor two classes inherit, with
// a default and an optional parameter; arguments spread into `super(…)`;
// a static override that calls the base's through `super`; a base's
// constructor that calls an override before the subclass's fields are set
// (JavaScript reads them `undefined`); a `protected` constructor; a
// parameter property that overrides one of the base; a field of the type
// `this`; `protected` and `private` members a subclass reaches through
// the base's methods; `super.m(…)` in an arrow function; an abstract
// getter implemented by a getter.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Defaults {
  x: number;
  constructor(x: number = 5, y?: string) {
    this.x = x + (y === undefined ? 0 : 100);
  }
}
class Once extends Defaults {}
class Twice extends Once {}
class Sum {
  s: number;
  constructor(...xs: number[]) {
    this.s = xs.reduce((a, b) => a + b, 0);
  }
}
class SpreadSum extends Sum {
  constructor(xs: number[]) {
    super(...xs);
  }
}
class SB {
  static m(): string {
    return "B";
  }
}
class SD extends SB {
  static m(): string {
    return "D" + super.m();
  }
}
class A1 {
  a = 1;
  constructor() {
    this.a = this.init();
  }
  init(): number {
    return 10;
  }
}
class B1 extends A1 {
  b = 2;
  init(): number {
    return 20;
  }
}
class C1 extends B1 {
  c = 3;
  init(): number {
    return 30 + this.b;
  }
}
class Guarded {
  protected constructor(public x: number) {}
}
class Open extends Guarded {
  constructor() {
    super(3);
  }
}
class PB {
  constructor(public x: number) {}
}
class PD extends PB {
  constructor(public override x: number, public y: number) {
    super(x * 2);
  }
}
class Link {
  next: this | null = null;
  link(n: this): this {
    this.next = n;
    return this;
  }
}
class NamedLink extends Link {
  name = "n";
}
class Counter {
  protected count = 1;
  private secret = 2;
  protected bump(): number {
    this.count += 1;
    return this.count + this.secret;
  }
}
class Runner extends Counter {
  run(): number {
    return this.bump() + this.count;
  }
}
class Val {
  v = 1;
  m(): number {
    return this.v;
  }
}
class Arrow extends Val {
  m(): number {
    const f = (): number => super.m() * 10;
    return f();
  }
}
abstract class Sized {
  abstract get size(): number;
  twice(): number {
    return this.size * 2;
  }
}
class Three extends Sized {
  get size(): number {
    return 3;
  }
}
function main(): number {
  check(new Once().x === 5 && new Twice(1).x === 1 && new Once(2, "s").x === 102, 1);
  check(new SpreadSum([4, 5]).s === 9, 2);
  check(SD.m() === "DB" && SB.m() === "B", 3);
  const c = new C1();
  check(Number.isNaN(c.a) && c.b === 2 && c.c === 3, 4);
  check(new Open().x === 3, 5);
  const pd = new PD(1, 2);
  check(pd.x === 1 && pd.y === 2, 6);
  const a = new NamedLink();
  const b = new NamedLink();
  b.name = "b";
  a.link(b);
  const nx = a.next;
  check(nx !== null && nx.name === "b", 7);
  check(new Runner().run() === 6, 8);
  check(new Arrow().m() === 10, 9);
  check(new Three().twice() === 6, 10);
  return failed;
}
