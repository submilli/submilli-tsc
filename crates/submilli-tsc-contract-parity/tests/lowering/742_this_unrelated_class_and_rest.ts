// result: 0
// A `this` narrowed by `instanceof` of a class neither the class nor a
// subclass extends (INT-075, I-378, D-499): a branch no value reaches,
// whose members read as the other class's; and a rest of an object pattern
// of `this` (I-372), the class's instance's rest, its members read by name,
// a subclass's own fields copied too.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Other {
  k = 1;
  m(): number {
    return this.k;
  }
}
class C {
  j = 5;
  t(): number {
    if (this instanceof Other) {
      const { k } = this;
      return this.k + this.j + this.m() + k;
    }
    if (this instanceof Error) {
      return this.message.length;
    }
    return 2;
  }
}
class D extends C {}
class P {
  v = 1;
  w = 2;
  rest(): number {
    const { v, ...rest } = this;
    return v + rest.w * 10 + Object.keys(rest).length * 100;
  }
  omitted(): number {
    const o: Omit<this, "v"> = this;
    return o.w;
  }
}
class Q extends P {
  x = 9;
}
function main(): number {
  check(new C().t() === 2 && new D().t() === 2, 1);
  check(new P().rest() === 121, 2);
  check(new Q().rest() === 221, 3);
  check(new P().omitted() === 2, 4);
  return failed;
}
