// result: 0
// Patterns of a `this` narrowed to a class in a branch no value reaches,
// held at TypeScript's `this & Other` (INT-077, I-476): in a local, in an
// array's element (a `for…of` head, a callback's parameter), a call's
// result (`id(this)`, a method's `this`), with a default and a rest (of
// `this` itself too, whose class has a method typed by its `this`), an
// assignment pattern, by a guard of the class.
// JavaScript never takes the branches: the methods return what follows
// them.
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
  a = 1;
  t = 5;
  self(): this | undefined {
    return this;
  }
  pair(): [this, number] {
    return [this, 1];
  }
}
function isOther(x: unknown): x is Other {
  return x instanceof Other;
}
function id<U>(u: U): U {
  return u;
}
class C {
  c = 3;
  local(): number {
    if (this instanceof Other) {
      const u = this;
      const { t, a } = u;
      return t + a;
    }
    return 1;
  }
  elements(): number {
    if (this instanceof Other) {
      let n = 0;
      for (const { t } of [this]) {
        n += t;
      }
      [this].forEach(({ a }) => {
        n += a;
      });
      return n;
    }
    return 2;
  }
  results(): number {
    if (this instanceof Other) {
      const { t } = id(this);
      const u = this.self()!;
      const { a } = u;
      const [v] = this.pair();
      const { t: q } = v;
      return t + a + q;
    }
    return 3;
  }
  defaults(): number {
    if (this instanceof Other) {
      const u = this;
      const { t = 2, ...r } = u;
      let a = 0;
      ({ a } = u);
      const { a: b, ...s } = this;
      return t + a + r.c + b + s.t;
    }
    return 4;
  }
  guarded(): number {
    if (isOther(this)) {
      const u = this;
      const { t } = u;
      return t;
    }
    return 5;
  }
}
function main(): number {
  const c = new C();
  check(c.local() === 1, 1);
  check(c.elements() === 2, 2);
  check(c.results() === 3, 3);
  check(c.defaults() === 4, 4);
  check(c.guarded() === 5, 5);
  check(c.c === 3, 6);
  return failed;
}
