// result: 0
// A `this` narrowed in a branch no value reaches that no one class reads
// (INT-090, I-448): a member two classes declare at types whose
// intersection neither holds (read where its place takes one's, as a
// statement, and called by the signature the call resolves to); a member
// two classes declare at one type; a key of several names; a pattern of
// names of the class and of another class, with a default, a rest and an
// assignment; a value tested as any object, cast, under `satisfies`, and
// passed where only the intersection fits. JavaScript never takes the
// branches.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Other {
  a = 1;
  k = 1;
  z = 3;
  x: number | string = 1;
  f(a: number): number {
    return a;
  }
}
class Third {
  a = "x";
  t = 2;
  x = 2;
  f(a: string): number {
    return a.length;
  }
}
class X {}
function both(o: { a: number; c: number }): number {
  return o.a + o.c;
}
class C {
  c = 3;
  j = 2;
  members(key: "a" | "t"): unknown {
    if (this instanceof Other) {
      if (this instanceof Third) {
        const s: string = this.a;
        const n: number = this.x;
        return String(this.a) + s + `${this.a}` + n + this.f(3) + String(this[key]);
      }
    }
    return "no";
  }
  statement(): unknown {
    if (this instanceof Other) {
      if (this instanceof Third) {
        this.a;
        return 1;
      }
    }
    return "no";
  }
  shared(): unknown {
    if (this instanceof Other) {
      if (this instanceof Third) {
        return this.a;
      }
    }
    return "no";
  }
  patterns(): number {
    if (this instanceof Other) {
      const { j, k = 7, ...rest } = this;
      let c = 0;
      let z = 0;
      ({ c, z } = this);
      return j + k + rest.z + c + z;
    }
    return 5;
  }
  values(): string {
    if (this instanceof Other) {
      if (this instanceof Third) {
        const o = { k: this as C };
        return (
          String("a" in this) +
          String(typeof this === "object") +
          String((this as object) instanceof X) +
          String((this satisfies Other).a) +
          String(o.k.c)
        );
      }
      return String(both(this));
    }
    return "no";
  }
}
class D extends C {
  d = 4;
}
function main(): number {
  const c = new C();
  check(c.members("a") === "no", 1);
  check(c.statement() === "no", 2);
  check(c.shared() === "no", 3);
  check(c.patterns() === 5, 4);
  check(c.values() === "no", 5);
  const d = new D();
  check(d.members("t") === "no" && d.patterns() === 5 && d.values() === "no", 6);
  return failed;
}
