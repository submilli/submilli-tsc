// result: 0
// An accessor's property is no storage that a field's check guards
// (INT-071; row `field-redeclaration-narrowing`, O-163): a concrete
// accessor that implements an abstract property or an abstract accessor
// at a narrower type is called by a write through the declaration above,
// as JavaScript's is, and a read gives what its getter returns.
// (PRF-020, D-933) The accessors are restated at the declaration's type
// above: an accessor narrowed below a writable property or accessor is
// rejected (`writable-member-invariance`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
abstract class Property {
  abstract v: string | number;
  put(): void {
    this.v = 5;
  }
}
class OverProperty extends Property {
  calls: number = 0;
  get v(): string | number {
    return "g" + this.calls;
  }
  set v(x: string | number) {
    this.calls += 1;
  }
}
abstract class Pair {
  abstract get v(): string | number;
  abstract set v(x: string | number);
  put(): void {
    this.v = 5;
  }
}
class OverPair extends Pair {
  calls: number = 0;
  get v(): string | number {
    return "h" + this.calls;
  }
  set v(x: string | number) {
    this.calls += 1;
  }
}
// A class below the accessor inherits it, and declares no field.
class Below extends OverPair {
  twice(): string {
    return String(this.v) + String(this.v);
  }
}
function main(): number {
  const a = new OverProperty();
  check(a.v === "g0", 1);
  a.put();
  check(a.v === "g1", 2);
  const b = new OverPair();
  check(b.v === "h0", 3);
  b.put();
  b.v = "x";
  check(b.v === "h2", 4);
  const c = new Below();
  c.put();
  check(c.twice() === "h1h1", 5);
  return failed;
}
