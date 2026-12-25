// result: 0
// trusts its guards: `"i" in x` tests no member's type
// A `this` narrowed by two guards to parts of no class (INT-090, I-450):
// in a declaration's pattern, an assignment's pattern (after one guard
// too), under `satisfies` and with an interface's guard, each name read off
// the instance where its class declares it and off the object `this` is
// otherwise (a subclass's field or getter); the rest of such a pattern,
// its member read (I-448).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface I {
  i: number;
}
function isI(x: object): x is I {
  return "i" in x;
}
class C {
  a = 1;
  j = 2;
  assigned(): string {
    if ("y" in this && "q" in this) {
      let a = 0;
      let y: unknown = 0;
      ({ a, y } = this);
      return String(a) + String(y);
    }
    return "3";
  }
  once(): string {
    if ("y" in this) {
      let a = 0;
      ({ a } = this);
      return String(a);
    }
    return "3";
  }
  declared(): string {
    if ("y" in this && "q" in this) {
      const { a, y, q } = this;
      return String(a) + String(y) + String(q);
    }
    return "4";
  }
  satisfied(): string {
    if ("y" in this && "q" in this) {
      return String((this satisfies C).a) + String((this satisfies C).y);
    }
    return "5";
  }
  guarded(): string {
    if ("y" in this && isI(this)) {
      const { a, i, y } = this;
      return String(a) + String(i) + String(y);
    }
    return "6";
  }
  rest(): number {
    if ("y" in this) {
      const { a, ...rest } = this;
      return a + rest.j;
    }
    return 7;
  }
}
class D extends C {
  y = 5;
  q = 6;
  i = 9;
}
class E extends C {
  get y(): number {
    return 7;
  }
  q = "e";
}
function main(): number {
  const c = new C();
  check(c.assigned() === "3" && c.once() === "3" && c.declared() === "4", 1);
  check(c.satisfied() === "5" && c.guarded() === "6" && c.rest() === 7, 2);
  const d = new D();
  check(d.assigned() === "15" && d.once() === "1" && d.declared() === "156", 3);
  check(d.satisfied() === "15" && d.guarded() === "195" && d.rest() === 3, 4);
  const e = new E();
  check(e.assigned() === "17" && e.declared() === "17e" && e.satisfied() === "17", 5);
  check(e.guarded() === "6" && e.rest() === 3, 6);
  return failed;
}
