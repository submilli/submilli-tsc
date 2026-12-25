// result: 0
// trusts its guards: no test is of an optional member
// A member of a `this` narrowed to no subclass that its class does not
// declare, by a key of one literal type that is no literal (INT-086,
// I-434): read, called (plainly, through `!` and `?.`) and written by the
// value's class, the key run once, after `this`, as JavaScript runs it.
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
function mark<T>(v: T): T {
  log += "t";
  return v;
}
const Z = "z";
const GO = "go";
class C {
  read(): string {
    if ("z" in this) {
      return String(this[key("z")]);
    }
    return "no";
  }
  readConst(): string {
    if ("z" in this) {
      return String(this[Z]);
    }
    return "no";
  }
  write(): string {
    if ("z" in this) {
      mark(this)[key("z")] = 5;
      return String(this.z);
    }
    return "no";
  }
  isG(): this is { go(): number } {
    return "go" in this;
  }
  call(): number {
    if (this.isG()) {
      return this[key("go")]();
    }
    return -1;
  }
  isOptionalG(): this is { go?(): number } {
    return true;
  }
  asserted(): number {
    if (this.isOptionalG()) {
      return this[key("go")]!() + (this[GO]?.() ?? 0);
    }
    return -1;
  }
  tested(): number | undefined {
    if (this.isOptionalG()) {
      return this[GO]?.();
    }
    return -1;
  }
}
class D extends C {
  z = 3;
}
class G extends C {
  v = 6;
  go(): number {
    return this.v;
  }
}
function main(): number {
  check(new D().read() === "3" && log === "k", 1);
  check(new C().read() === "no" && log === "k", 2);
  check(new D().readConst() === "3", 3);
  log = "";
  check(new D().write() === "5" && log === "tk", 4);
  log = "";
  check(new G().call() === 6 && log === "k", 5);
  check(new D().call() === -1, 6);
  log = "";
  check(new G().asserted() === 12 && log === "k", 7);
  check(new D().tested() === undefined && new G().tested() === 6, 8);
  return failed;
}
