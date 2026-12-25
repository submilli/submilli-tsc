// result: 0
// trusts its guards: an `I` is wider than the class it tests
// The forms of a `this` narrowed in a branch no value reaches that the
// full lowering left (INT-097): a pattern of a computed name, of a key of
// several names, of an array pattern's element and of a name of a part of
// no class (I-473); a part's `this` as a comma's value, a
// receiver's, a condition's, `typeof`'s and a statement's, nested (I-474);
// a member as a destructuring assignment's target (with a default, nested)
// and as a `for…of` head's, of the class's own member, of a part's, a
// setter wider than its getter, a getter-only part, a part beside
// another, a `for…in` head, through a comma (I-475); a value of TypeScript's `this & Other & Third` held in a local,
// an array's element, a callback's parameter, a call's result and a
// literal's property, taken apart by a pattern (with a rest; an optional
// member of one part read through the part that declares it required),
// its field and the class's method called, and beside an `in` guard's or
// an interface guard's part (I-476). (A generic part, which TypeScript
// types by `any` type arguments, is row `any-ban`'s error, STC0065.)
// JavaScript never takes the branches: each method returns what follows
// them, and nothing a branch holds runs.
let failed = 0;
let ran = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function size(n: number): number {
  ran = ran + 1;
  return n;
}
function id<U>(u: U): U {
  ran = ran + 1;
  return u;
}
class Other {
  k = 1;
  a = 1;
  t = 5;
  readonly r: number = 1;
  m(): number {
    return 2;
  }
  get g(): number {
    return 1;
  }
  o?: number;
  get w(): number {
    return 1;
  }
  set w(v: number | string) {}
}
class Third {
  a = "x";
  t = 2;
  r = 3;
  m = (): number => 3;
  g = 7;
  o = 4;
  h = (n: number): number => n;
}
class Box {
  a!: string;
  t = 2;
}
interface I {
  q: number;
}
function isI(x: unknown): x is I {
  return x instanceof Third;
}
class C {
  c = 3;
  own(): number {
    return 1;
  }
  patterns(key: "t" | "c"): number {
    if (this instanceof Other) {
      const { ["k"]: k } = this;
      const { [key]: v } = this;
      const [{ k: j, c }] = [this];
      return k + v + j + c;
    }
    if (this instanceof Other && this instanceof Third) {
      const { ["t"]: t } = this;
      const { [key]: v } = this;
      const [{ t: s }] = [this];
      return t + v + s;
    }
    if (this instanceof Other && "z" in this) {
      const { z, k } = this;
      const [{ t, c }] = [this];
      return k + t + c + (z === 1 ? 1 : 0);
    }
    if (this instanceof Other && isI(this)) {
      const { q, k } = this;
      return q + k;
    }
    return 1;
  }
  commas(): number {
    if (this instanceof Box) {
      const t = (size(1), this).t;
      if ((size(2), this)) {
        size(3);
      }
      const s = typeof (size(4), this);
      (size(5), (size(6), this.a));
      const x: unknown = (size(7), this.a) ?? 0;
      return t + s.length + (x === 0 ? 1 : 0);
    }
    if (this instanceof Other && this instanceof Third) {
      const u = (size(8), this);
      return size((size(9), this).a + 1) + u.t;
    }
    return 2;
  }
  targets(): number {
    if (this instanceof Other && this instanceof Third) {
      [this.a] = [1 as never];
      ({ p: this.a } = { p: 1 as never });
      for (this.a of [] as never[]) {
      }
      [[this.r]] = [[1 as never]];
      [this.t = 3] = [];
      [this.g] = [7];
      return 7;
    }
    if (this instanceof Other) {
      [this.w] = ["s"];
      return 10;
    }
    if (this instanceof Box && this instanceof Other) {
      [this.a] = [1 as never];
      return 11;
    }
    if (this instanceof Box) {
      for (this.a of ["x"]) {
      }
      ({ a: this.a } = { a: "y" });
      [this.t] = [4];
      for (this.a in { p: 1 }) {
      }
      [(size(1), this).a] = ["z"];
      return 8;
    }
    if (this instanceof Other && "z" in this) {
      [this.t] = [2];
      for (this.t of [1, 2]) {
      }
      return 9;
    }
    return 3;
  }
  held(): number {
    if (this instanceof Other && this instanceof Third) {
      const u = this;
      const { t, c, k, g, m, r } = u;
      let n = t + c + k + g + r + (typeof m === "function" ? 1 : 0);
      for (const { t: e } of [this]) {
        n += e;
      }
      [this].forEach(({ t: e }) => {
        n += e;
      });
      const { t: w } = id(this);
      const { p: { t: q } } = { p: this };
      const { k: e, ...rest } = u;
      let s = 0;
      ({ t: s } = u);
      const { o } = u;
      return n + w + q + rest.t + s + e + o + u.o + u.h(1) + u.own();
    }
    if (this instanceof Other && "z" in this) {
      const u = this;
      const { t, c, z } = u;
      let n = t + c + (z === 1 ? 1 : 0);
      for (const { t: e } of [this]) {
        n += e;
      }
      return n;
    }
    if (this instanceof Other && isI(this)) {
      const u = this;
      const { q, k } = u;
      return q + k;
    }
    return 4;
  }
}
function main(): number {
  const c = new C();
  check(c.patterns("t") === 1, 1);
  check(c.commas() === 2, 2);
  check(c.targets() === 3, 3);
  check(c.held() === 4, 4);
  check(c.c === 3, 5);
  // (Nothing a branch holds runs: no call of `size` or `id`.)
  check(ran === 0, 6);
  return failed;
}
