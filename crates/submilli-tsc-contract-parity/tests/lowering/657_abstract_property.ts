// result: false|5|7|true|p|c|undefined|3|4|9
// An abstract property (INT-070, CD-023's `abstract_property`): no storage
// of its class, so the base's constructor sees no property; a subclass
// defines it by a field, a parameter property or a constructor's write,
// or implements it by an accessor (the prototype's, found); optional, and
// generic.
abstract class S {
  // (PRF-020, D-933) readonly: `G` implements it by a getter alone, which a
  // writable property's view rejects (`readonly-member-view`).
  abstract readonly x: number;
  inBase: boolean;
  constructor() {
    this.inBase = "x" in this;
  }
  read(): number {
    return this.x;
  }
}
class F extends S {
  x = 5;
}
class G extends S {
  get x(): number {
    return 7;
  }
}
abstract class Named {
  abstract readonly id: string;
  show(): string {
    return this.id;
  }
}
class P extends Named {
  constructor(public readonly id: string) {
    super();
  }
}
class C extends Named {
  readonly id: string;
  constructor(v: string) {
    super();
    this.id = v;
  }
}
abstract class O {
  abstract y?: number;
  read(): string {
    return String(this.y);
  }
}
class O1 extends O {
  y?: number;
}
class O2 extends O {
  y = 3;
}
abstract class Gen<T> {
  abstract v: T;
  get(): T {
    return this.v;
  }
}
class N extends Gen<number> {
  v = 4;
}
function main(): string {
  const f = new F();
  const g = new G();
  return [
    String(f.inBase),
    String(f.read()),
    String(g.read()),
    String(g.inBase),
    new P("p").show(),
    new C("c").show(),
    new O1().read(),
    new O2().read(),
    String(new N().get()),
    String(f.read() + 4),
  ].join("|");
}
