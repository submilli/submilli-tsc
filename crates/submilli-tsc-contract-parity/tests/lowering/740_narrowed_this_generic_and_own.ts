// result: 0
// trusts its guards: `"greet" in this` tests no method's type
// A member of a `this` narrowed to no subclass of its class that the class
// does not declare (INT-075, D-499): a generic subclass's member, read at
// its instance of `unknown` arguments (I-374); the rest of the values (an
// instance of the class itself) reading its own property, which a write
// gave it, or `undefined`; its call calling the function the property
// holds; a `this` reached through commas,
// whose left operands run first (I-380).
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
interface Greeter {
  greet(): string;
}
class C {
  name = "c";
  isGreeter(): this is Greeter {
    return "greet" in this;
  }
  read(): unknown {
    if ("z" in this) {
      return this.z;
    }
    return "none";
  }
  key(): unknown {
    if ("z" in this) {
      return this["z"];
    }
    return "none";
  }
  call(): string {
    if (this.isGreeter()) {
      return this.greet();
    }
    return "no";
  }
  comma(): unknown {
    if ("z" in this) {
      return (log += "x", this).z;
    }
    return "n";
  }
  commaCall(): string {
    if (this.isGreeter()) {
      return (log += "y", (this)).greet();
    }
    return "no";
  }
}
class D<T> extends C {
  z: T;
  constructor(z: T) {
    super();
    this.z = z;
  }
  greet(): string {
    return "d" + String(this.z);
  }
}
class E extends C {
  z = 4;
}
function main(): number {
  const d = new D<string>("s");
  check(d.read() === "s" && d.key() === "s" && d.call() === "ds", 1);
  const n = new D<number>(5);
  check(n.read() === 5 && n.call() === "d5", 2);
  check(new E().read() === 4 && new E().call() === "no", 3);
  const c = new C();
  check(c.read() === "none" && c.call() === "no", 4);
  // (PRF-020, D-933) a cast, not an annotation: `C` declares no `z`, which a
  // view with the optional member rejects (`optional-member-width`); the
  // instance's own property is the subject. (PRF-396: nor does a cast add a
  // function, which no test tells, `cast-adds-optional-member`.)
  const o = c as { z?: number; name: string };
  o.z = 1;
  check(c.read() === 1 && c.key() === 1, 5);
  Object.assign(c, { greet: (): string => "own " + c.name });
  check(c.call() === "own c", 6);
  log = "";
  check(new E().comma() === 4 && c.comma() === 1 && new C().comma() === "n", 7);
  check(log === "xx", 8);
  log = "";
  check(d.commaCall() === "ds" && c.commaCall() === "own c" && log === "yy", 9);
  return failed;
}
