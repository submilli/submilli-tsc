// result: 0
// trusts its guards: no test is of an optional member
// A write of a member of a `this` narrowed to no subclass that its class
// does not declare (INT-075, I-377, D-499), by the value's class: each
// subclass's field (a generic one's too), the rest's own property, which
// JavaScript defines on an instance whose class does not declare it; `=`,
// by a literal key, an assignment pattern's target, as a value, through
// commas and a logical assignment under a guard.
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
interface Z {
  z?: number;
}
class C {
  isZ(): this is Z {
    return true;
  }
  set(): number {
    if ("z" in this) {
      this.z = 1;
      this["z"] = 2;
      log += String(this.z);
      return 1;
    }
    return 0;
  }
  value(): unknown {
    if ("z" in this) {
      const r = (this.z = 7);
      return r;
    }
    return "no";
  }
  pattern(): number {
    if ("z" in this) {
      [this.z] = [5];
      ({ a: this.z } = { a: 6 });
      const r = ([this.z] = [8]);
      return r[0];
    }
    return 0;
  }
  comma(): unknown {
    if ("z" in this) {
      (log += "c", this).z = 9;
      return this.z;
    }
    return "no";
  }
  fill(): unknown {
    if (this.isZ()) {
      const r = (this.z ??= 5);
      return r;
    }
    return "no";
  }
}
class D extends C {
  z = 4;
}
class E extends C {
  z: unknown = "e";
}
function main(): number {
  const d = new D();
  check(d.set() === 1 && d.z === 2, 1);
  const c = new C();
  // (PRF-020, D-933) a cast, not an annotation: `C` declares no `z`, which a
  // view with the optional member rejects (`optional-member-width`); the
  // instance's own property is the subject. (PRF-396: with no method beside
  // it, which no test tells, `cast-adds-optional-member`.)
  const o = c as { z?: number };
  o.z = 5;
  check(c.set() === 1 && o.z === 2, 2);
  const e = new E();
  e.set();
  check(e.z === 2, 3);
  check(d.value() === 7 && d.z === 7, 4);
  check(c.comma() === 9 && o.z === 9, 5);
  check(new C().value() === "no", 6);
  const f = new C();
  check(f.fill() === 5 && "z" in f, 7);
  check(new D().fill() === 4, 8);
  check(d.pattern() === 8 && d.z === 8 && new C().pattern() === 0, 10);
  check(log === "222c", 11);
  return failed;
}
