// result: 0
// trusts its guards: `Greeter` is wider than the `D` it tests
// A `this` narrowed to what is no subclass of its class (INT-065, D-428,
// D-444): as a value, its class's instance; a member its class does not
// declare, the member of the subclass that declares it (`E` redeclares
// `greet`), `undefined` for the rest; a member its class declares, as
// before.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Greeter {
  greet(): string;
}
class C {
  v = 3;
  isGreeter(): this is Greeter {
    return this instanceof D;
  }
  value(): number {
    if ("z" in this) {
      return g(this);
    }
    return 0;
  }
  member(): unknown {
    if ("z" in this) {
      return this.z;
    }
    return "no";
  }
  call(): string {
    if (this.isGreeter()) {
      return this.greet();
    }
    return "none";
  }
  own(): number {
    if ("z" in this) {
      const { v } = this;
      return v + this.v;
    }
    return 0;
  }
}
class D extends C {
  z = 4;
  greet(): string {
    return "hi";
  }
}
class E extends D {
  override greet(): string {
    return "yo";
  }
}
class F extends C {}
function g(c: C): number {
  return c.v;
}
function main(): number {
  check(new D().value() === 3 && new C().value() === 0, 1);
  check(new D().member() === 4 && new C().member() === "no" && new F().member() === "no", 2);
  check(new E().member() === 4, 5);
  check(new D().call() === "hi" && new E().call() === "yo" && new C().call() === "none", 3);
  check(new E().own() === 6 && new F().own() === 0, 4);
  return failed;
}
