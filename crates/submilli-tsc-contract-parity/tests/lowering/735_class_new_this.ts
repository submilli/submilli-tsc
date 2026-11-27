// result: 0
// `new this(…)` in a static member (INT-074, I-353): each copy constructs
// the class it runs on, its arguments bound to that class's constructor
// (a constructor of fewer parameters takes the ones it declares, every
// argument evaluated, a spread's too; one of wider or more optional ones,
// or of a rest parameter, takes them), the instance viewed at the
// checker's type; written type arguments are the base's, a class of none
// extending a generic base; an abstract subclass is constructed, its
// abstract method absent (row `abstract-this-construct`, `Proposed`).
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
function note(s: string): number {
  log += s;
  return s.length;
}
class P {
  n: number;
  constructor(n: number) {
    this.n = n;
  }
  static make(): P {
    return new this(note("a"));
  }
  tag(): number {
    return 1;
  }
}
class Same extends P {
  constructor(n: number) {
    super(n * 10);
  }
  tag(): number {
    return 2;
  }
}
class Fewer extends P {
  constructor() {
    super(7);
  }
  tag(): number {
    return 3;
  }
}
class Wider extends P {
  constructor(n: number | string, extra?: string) {
    super(typeof n === "number" ? n + 100 : 0);
  }
  tag(): number {
    return 4;
  }
}
class Inherits extends P {}
const PAIR: [number, number] = [3, 4];
class R {
  n: number;
  constructor(...xs: number[]) {
    this.n = xs.length;
  }
  static make(): R {
    return new this(1, 2);
  }
}
class RNone extends R {
  constructor() {
    super(9, 9, 9);
  }
}
class F {
  n: number;
  constructor(a: number) {
    this.n = a;
  }
  static make(): F {
    return new this(4);
  }
  static spread(): F {
    return new this(...([5] as [number]));
  }
}
class FRest extends F {
  constructor(...xs: number[]) {
    super(xs.length * 10 + xs[0]);
  }
}
class S2 {
  n: number;
  constructor(a: number, b: number) {
    this.n = a + b;
  }
  static make(): S2 {
    return new this(...PAIR);
  }
}
class S1 extends S2 {
  constructor(a: number) {
    super(a, 100);
  }
}
abstract class Ab extends P {
  abstract m(): number;
}
class Box<T> {
  items: T[] = [];
  static empty(): Box<number> {
    return new this<number>();
  }
  size(): number {
    return this.items.length;
  }
}
class NumBox extends Box<number> {
  size(): number {
    return 42;
  }
}
function main(): number {
  const p = P.make();
  check(p instanceof P && p.tag() === 1 && p.n === 1, 1);
  const s = Same.make();
  check(s instanceof Same && s.tag() === 2 && s.n === 10, 2);
  const f = Fewer.make();
  check(f instanceof Fewer && f.tag() === 3 && f.n === 7, 3);
  const w = Wider.make();
  check(w instanceof Wider && w.tag() === 4 && w.n === 101, 4);
  const i = Inherits.make();
  check(i instanceof Inherits && i.n === 1, 5);
  check(log === "aaaaa", 6);
  check(NumBox.empty() instanceof NumBox && NumBox.empty().size() === 42, 7);
  check(Box.empty().size() === 0, 8);
  check(R.make().n === 2 && RNone.make().n === 3 && RNone.make() instanceof RNone, 9);
  check(FRest.make().n === 14 && FRest.spread().n === 15 && F.make().n === 4, 10);
  check(S1.make().n === 103 && S2.make().n === 7, 11);
  const ab = Ab.make();
  let absent = false;
  if (ab instanceof Ab) {
    try {
      ab.m();
    } catch (e) {
      absent = e instanceof TypeError;
    }
  }
  check(absent, 12);
  return failed;
}
