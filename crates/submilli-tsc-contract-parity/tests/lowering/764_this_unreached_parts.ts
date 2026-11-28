// result: 0
// A `this` narrowed in a branch no value reaches (INT-086, I-431, I-433):
// twice, to two unrelated classes or to a subclass and an unrelated
// class, each member read off the class that has it; a pattern of names
// of the class or of the other class; a generic class's narrowing, viewed
// at its type parameters' constraints; writes, calls, a loop and a
// closure inside. JavaScript never takes the branches.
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
  b?: number;
  arr: number[] = [1];
  m(): number {
    return this.a;
  }
}
class Third {
  t = 2;
  n(): number {
    return 3;
  }
}
class Box<T extends string> {
  k: T[] = [];
  n = 2;
  size(): number {
    return this.k.length;
  }
}
function take(o: Other): number {
  return o.a;
}
class C {
  c = 3;
  j = 5;
  twice(): unknown {
    if (this instanceof Other) {
      if (this instanceof Third) {
        this.t = 4;
        return this.a + this.t + this.c + this["t"] + this.n() + this.m();
      }
      return take(this);
    }
    return "no";
  }
  pattern(): number {
    if (this instanceof Other) {
      const { j } = this;
      const { a } = this;
      let c = 0;
      ({ c } = this);
      return j + a + c;
    }
    return 7;
  }
  generic(): number {
    if (this instanceof Box) {
      const { n } = this;
      return this.k.length + this.size() + this.j + n;
    }
    return 8;
  }
  inside(): unknown {
    if (this instanceof Other) {
      this.a += 1;
      this.a++;
      delete this.b;
      let sum = 0;
      for (const v of this.arr) {
        sum += v;
      }
      const f = (): number => this.a + this.c;
      return sum + f() + (this.b ?? 0) + (this.m?.() ?? 0);
    }
    return "no";
  }
}
class D extends C {
  d = 4;
  mixed(): unknown {
    if (this instanceof D) {
      if (this instanceof Other) {
        return this.a + this.d + this.c;
      }
      return this.d;
    }
    return "no";
  }
}
function main(): number {
  const c = new C();
  check(c.twice() === "no", 1);
  check(c.pattern() === 7, 2);
  check(c.generic() === 8, 3);
  check(c.inside() === "no", 4);
  const d = new D();
  check(d.mixed() === 4 && d.twice() === "no" && d.pattern() === 7, 5);
  return failed;
}
