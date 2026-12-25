// result: 0
// trusts its guards: no test is of an optional member
// A `delete` of a narrowed `this`'s member that a subclass declares as a
// method or an accessor (INT-090, I-448): JavaScript keeps the prototype's
// member, removes no own property and gives `true`; a subclass's optional
// field beside them is removed; by name and by a key of one literal type.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function key<T extends string>(k: T): T {
  return k;
}
class C {
  isZ(): this is { z?: number } {
    return true;
  }
  t(): boolean {
    if (this.isZ()) {
      return delete this.z;
    }
    return false;
  }
  k(): boolean {
    if (this.isZ()) {
      return delete this[key("z")];
    }
    return false;
  }
}
class D extends C {
  z(): number {
    return 1;
  }
}
class E extends C {
  get z(): number {
    return 7;
  }
}
class F extends C {
  z?: number = 4;
}
function main(): number {
  check(new C().t() && new C().k(), 1);
  const d = new D();
  check(d.t() && d.k() && d.z() === 1, 2);
  const e = new E();
  check(e.t() && e.k() && e.z === 7, 3);
  const f = new F();
  check(f.z === 4 && f.t() && f.z === undefined, 4);
  const g = new F();
  check(g.k() && g.z === undefined, 5);
  return failed;
}
