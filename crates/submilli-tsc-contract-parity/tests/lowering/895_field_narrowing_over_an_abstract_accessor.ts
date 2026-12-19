// result: 0
// A field that implements an abstract accessor at a narrower type (INT-071,
// D-736; the operator's O-163, row `field-redeclaration-narrowing`): the
// field is the property's storage, so code that sees the abstract
// declaration writes what its setter takes, and the read through the
// class checks the value. JavaScript runs no check, so checks 2, 4, 6, 8
// and 11 state Submilli's result (a `TypeError` that names the field)
// where JavaScript reads the value the field's type excludes.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
abstract class Holder {
  abstract get v(): { a: number } | number;
  abstract set v(x: { a: number } | number);
  poke(): void {
    this.v = 5;
  }
}
class Boxed extends Holder {
  v: { a: number } = { a: 1 };
}
abstract class Named {
  abstract get name(): string | null;
  abstract set name(x: string | null);
  clear(): void {
    this.name = null;
  }
}
class Person extends Named {
  name: string = "p";
}
abstract class Sized {
  abstract get n(): number | string;
  abstract set n(x: number | string);
  put(): void {
    this.n = "s";
  }
}
class Fixed extends Sized {
  constructor(public n: number) {
    super();
  }
}
// The setter's type is what code above writes, where the getter's is
// narrower.
abstract class Wide {
  abstract get w(): number;
  abstract set w(x: number | string);
  put(): void {
    this.w = "s";
  }
}
class Narrow extends Wide {
  w: number = 1;
}
// A field of the accessor's own type takes no check.
class Same extends Sized {
  n: number | string = 1;
}
// An abstract accessor that a class in the middle declares again is no
// storage either: the field below is checked against the topmost
// declaration. (PRF-020, D-933) The middle class declares it again at the
// topmost's type: an accessor pair narrowed below a writable one is
// rejected (`writable-member-invariance`).
abstract class Top {
  abstract get t(): string | number;
  abstract set t(x: string | number);
  put(): void {
    this.t = 5;
  }
}
abstract class Middle extends Top {
  abstract get t(): string | number;
  abstract set t(x: string | number);
}
class Bottom extends Middle {
  t: string = "b";
}
function throws(read: () => unknown): boolean {
  try {
    read();
    return false;
  } catch (e) {
    return e instanceof TypeError;
  }
}
function main(): number {
  const b = new Boxed();
  check(b.v.a === 1, 1);
  b.poke();
  check(throws(() => b.v), 2);
  const p = new Person();
  check(p.name === "p", 3);
  p.clear();
  check(throws(() => p.name), 4);
  const f = new Fixed(3);
  check(f.n === 3, 5);
  f.put();
  check(throws(() => f.n), 6);
  const w = new Narrow();
  check(w.w === 1, 7);
  w.put();
  check(throws(() => w.w), 8);
  const s = new Same();
  s.put();
  check(s.n === "s", 9);
  const bottom = new Bottom();
  check(bottom.t === "b", 10);
  bottom.put();
  check(throws(() => bottom.t), 11);
  return failed;
}
