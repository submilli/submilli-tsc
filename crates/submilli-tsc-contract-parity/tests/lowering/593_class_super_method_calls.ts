// result: 0
// `super.m(...)` (INT-063): a base's method called through `super` from
// an override, from a constructor, from an accessor and from an arrow
// function in a method; a method two levels up (`super` names the nearest
// class that declares it); a chain where each level adds to the result;
// arguments evaluated in order; the base's body runs with the subclass's
// instance, so its own calls dispatch to the overrides.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class A {
  n = 1;
  greet(who: string): string {
    return "A:" + who + this.tag();
  }
  tag(): string {
    return "a";
  }
  base(): number {
    return 100;
  }
}
class B extends A {
  started: string;
  constructor() {
    super();
    this.started = super.greet("ctor");
  }
  greet(who: string): string {
    return "B(" + super.greet(who) + ")";
  }
  tag(): string {
    return "b";
  }
  get label(): string {
    return super.greet("get");
  }
  later(): () => string {
    return () => super.greet("arrow");
  }
}
class C extends B {
  greet(who: string): string {
    return "C[" + super.greet(who) + "]";
  }
  tag(): string {
    return "c";
  }
  top(): number {
    return super.base() + this.n;
  }
}
let order = "";
function arg(s: string): string {
  order += s;
  return s;
}
class Pair {
  join(a: string, b: string): string {
    return a + b;
  }
}
class Pair2 extends Pair {
  join(a: string, b: string): string {
    return "<" + super.join(a, b) + ">";
  }
}
function main(): number {
  const b = new B();
  check(b.started === "A:ctorb", 1);
  check(b.greet("x") === "B(A:xb)", 2);
  check(b.label === "A:getb", 3);
  check(b.later()() === "A:arrowb", 4);
  const c = new C();
  check(c.greet("y") === "C[B(A:yc)]", 5);
  check(c.started === "A:ctorc", 6);
  check(c.top() === 101, 7);
  const a: A = c;
  check(a.greet("z") === "C[B(A:zc)]", 8);
  check(new Pair2().join(arg("p"), arg("q")) === "<pq>" && order === "pq", 9);
  return failed;
}
