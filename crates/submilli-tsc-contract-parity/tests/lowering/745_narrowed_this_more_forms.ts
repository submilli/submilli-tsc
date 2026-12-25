// result: 0
// trusts its guards: no test is of an optional member
// More forms of a narrowed `this` (INT-075, D-499, review round 1): reads
// narrowed by a write, a test or `typeof` after the guard; an own
// property's call where no subclass declares the member; a write of the
// class's type parameter into a generic subclass's member its `extends`
// maps to it; a numeric key; writes through `!` and `satisfies`; a guard's
// method called by a literal key; a generic subclass's member of a
// constrained type parameter.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  isZ(): this is { z?: number } {
    return true;
  }
  written(): string {
    if (this.isZ()) {
      this.z = 3;
      return this.z.toFixed(1);
    }
    return "no";
  }
  tested(): string {
    if (this.isZ() && this.z !== undefined) {
      return this.z.toFixed(1);
    }
    if ("z" in this && typeof this.z === "number") {
      return String(this.z + 1);
    }
    return "no";
  }
  asserted(): string {
    if (this.isZ()) {
      this.z! = 1;
      (this.z satisfies number | undefined) = 2;
      return "ok";
    }
    return "none";
  }
}
class D extends C {
  z?: number = 4;
}
interface Greeter {
  greet(): string;
}
class L {
  isG(): this is Greeter {
    return "greet" in this;
  }
  call(): string {
    if (this.isG()) {
      return this.greet() + this["greet"]();
    }
    return "no";
  }
}
class B<T> {
  w(v: T): string {
    if ("z" in this) {
      this.z = v;
      return String(this.z);
    }
    return "no";
  }
}
class E<V> extends B<V> {
  z: V;
  constructor(v: V) {
    super();
    this.z = v;
  }
}
class N {
  isN(): this is { 0?: number } {
    return true;
  }
  m(): unknown {
    if (this.isN()) {
      this[0] = 1;
      [this[0]] = [3];
      return this[0];
    }
    return "no";
  }
}
class K extends N {
  0?: number = 5;
}
class Q extends C {}
class S {
  isZ(): this is { z?: number } {
    return true;
  }
  read(): string {
    if (this.isZ() && this.z !== undefined) {
      return this.z.toFixed(1);
    }
    return "no";
  }
}
class R<T extends number> extends S {
  z?: T;
}
function main(): number {
  const d = new D();
  check(d.written() === "3.0" && new C().written() === "3.0", 1);
  check(new D().tested() === "4.0" && new C().tested() === "no", 2);
  const q = new Q();
  q.asserted();
  check(d.asserted() === "ok" && d.z === 2 && "z" in q, 3);
  const l = new L();
  check(l.call() === "no", 4);
  // (PRF-020, D-933) a cast, not an annotation: `L` declares no `greet`, which a
  // view with the optional member rejects (`optional-member-width`); the
  // instance's own property is the subject.
  const o = l as { greet?: () => string; call(): string };
  o.greet = (): string => "own";
  check(l.call() === "ownown", 5);
  const e = new E<string>("q");
  check(e.w("s") === "s" && e.z === "s" && new B<number>().w(1) === "no", 6);
  const k = new K();
  check(k.m() === 3 && k[0] === 3 && new N().m() === 3, 7);
  const r = new R<1>();
  check(r.read() === "no" && new S().read() === "no", 8);
  r.z = 1;
  check(r.read() === "1.0", 9);
  return failed;
}
