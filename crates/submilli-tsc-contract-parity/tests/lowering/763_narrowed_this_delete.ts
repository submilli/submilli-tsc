// result: 0
// trusts its guards: no test is of an optional member
// A `delete` of a member of a `this` narrowed to no subclass that its
// class does not declare (INT-086, I-430): JavaScript removes the own
// property of whatever object `this` is, by the value's class: a subclass
// that declares it optional, and the rest's own property (one a write
// gave it); by a key of one literal type too, run after `this`.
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
const K = "z";
class C {
  isZ(): this is { z?: number } {
    return true;
  }
  drop(): boolean {
    if (this.isZ()) {
      return delete this.z;
    }
    return false;
  }
  dropByKey(): string {
    if (this.isZ()) {
      delete this[key("z")];
      return String(this.z) + ("z" in this ? "in" : "out");
    }
    return "no";
  }
  dropByConst(): number | undefined {
    if (this.isZ()) {
      delete this[K];
      return this.z;
    }
    return -1;
  }
  give(): void {
    if (this.isZ()) {
      this.z = 7;
    }
  }
  read(): number | undefined {
    if (this.isZ()) {
      return this.z;
    }
    return -1;
  }
}
class D extends C {
  z?: number = 4;
}
class E extends C {}
function main(): number {
  const d = new D();
  check(d.read() === 4, 1);
  check(d.drop() === true, 2);
  check(d.read() === undefined && !("z" in d), 3);
  check(new D().dropByKey() === "undefinedout" && log === "k", 4);
  check(new D().dropByConst() === undefined, 5);
  const e = new E();
  e.give();
  check(e.read() === 7, 6);
  check(e.drop() === true && e.read() === undefined, 7);
  e.give();
  check(e.dropByKey() === "undefinedout" && log === "kk", 8);
  check(new C().drop() === true && new C().read() === undefined, 9);
  return failed;
}
