// result: 0
// Views of a class's instance: a narrowed `this` (`this instanceof D`,
// read and called at the subclass), a member that every class of a
// union inherits from one class (`u.m()`, `u.v` of a `B | C`, written
// too), a member of a class's instance read through an intersection with
// it (`x.n` of a `C & { extra?: number }`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class A {
  v: number = 1;
  m(): number {
    return this.v;
  }
  kind(): string {
    if (this instanceof B) {
      return "B" + this.b + this.onlyB();
    }
    if (this instanceof C) {
      return "C" + this.c;
    }
    return "A";
  }
}
class B extends A {
  b: number = 2;
  onlyB(): string {
    return "!";
  }
}
class C extends A {
  c: number = 3;
  m(): number {
    return 30;
  }
}
class N {
  n: number = 4;
  // (PRF-020, D-933) declared so that `N` meets the optional member of the
  // intersection it is held at (`optional-member-width`).
  extra?: number;
  twice(): number {
    return this.n * 2;
  }
}
function pick(i: number): B | C {
  return i === 0 ? new B() : new C();
}
function main(): number {
  check(new B().kind() === "B2!" && new C().kind() === "C3" && new A().kind() === "A", 1);
  const u = pick(0);
  check(u.m() === 1 && u.v === 1, 2);
  // (PRF-021, D-935) union-member-write: the inherited member is written on
  // each class of the union, narrowed by `instanceof`.
  if (u instanceof B) u.v = 5;
  else u.v = 5;
  check(u.m() === 5, 3);
  const w = pick(1);
  check(w.m() === 30 && w.v === 1, 4);
  const items = [new B(), new C()];
  check(items[1].m() === 30 && items[0].v === 1, 5);
  if (w instanceof B) w.v += 2;
  else w.v += 2;
  check(w.v === 3, 6);
  const x: N & { extra?: number } = new N();
  check(x.n === 4 && x.twice() === 8, 7);
  x.n = 6;
  check(x.twice() === 12, 8);
  return failed;
}
