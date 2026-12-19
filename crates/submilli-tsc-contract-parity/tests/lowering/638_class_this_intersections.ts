// result: 0
// A value of `this & { … }` (I-341, INT-064): the class's instance
// refined by an object type, whose members are the class's and the
// refinement's, in a class and in a generic class.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class P {
  v = 1;
  // (PRF-020, D-933) declared so that `this` meets the refinement's optional
  // member (`optional-member-width`).
  extra?: number;
  m(): number {
    return 2;
  }
  c(): number {
    const u: this & { extra?: number } = this;
    return u.m() + u.v + (u.extra ?? 0);
  }
  d(): number {
    const u: (this & { extra?: number }) | { w: string } = this;
    return "m" in u ? u.m() : 0;
  }
}
class B<T> {
  // (PRF-020, D-933) as in `P`.
  extra?: number;
  constructor(public v: T) {}
  self(): this {
    return this;
  }
  c(): T {
    const u: this & { extra?: number } = this;
    return u.v;
  }
}
function main(): number {
  const p = new P();
  check(p.c() === 3, 1);
  check(p.d() === 2, 2);
  const b = new B(3);
  check(b.self().v === 3 && b.c() === 3, 3);
  return failed;
}
