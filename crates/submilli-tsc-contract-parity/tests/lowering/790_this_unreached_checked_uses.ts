// result: 0
// The uses of a `this` narrowed in a branch no value reaches that no
// class's view types (INT-093, I-449, I-471): a member two classes declare
// at two types (TypeScript's `never`) as an operator's operand, a `switch`'s
// value, an element, a property, in places of other types and with no
// place; a key's read into a place of `number`; a pattern name of two
// types; a value of a class's place and of the intersection's cast;
// writes (logical ones too); conditions and a comma's value; each arm of
// a use's walk (`delete`, a tagged template, `!`, `<T>`, a
// `for`'s and a `do`'s condition, `void`). (A generic class's members,
// which TypeScript types by `any` type arguments, are row `any-ban`'s
// error, STC0065, and an update of a `never` is row
// `generic-update-write`'s, STC0069.)
// JavaScript never takes the branches: the methods return what follows
// them, and the instances keep their fields. (`C` extends `Y`: a class's
// place holds only its instances, row `nominal-classes`, PRF-019.)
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
  j = "s";
  o?: { p: number };
  tag(s: readonly string[]): number {
    return s.length;
  }
}
class Third {
  a = "x";
  t = 2;
  o?: { p: string };
  tag(s: readonly string[]): string {
    return s[0] ?? "";
  }
}
class Y {
  a = 1;
  c = 3;
}
function take(y: Y): number {
  return y.c;
}
function size(n: number): number {
  return n;
}
class C extends Y {
  override c = 3;
  j = 2;
  operands(k: "a" | "t"): unknown {
    if (this instanceof Other) {
      if (this instanceof Third) {
        const b: boolean = this.a;
        const n: number = this[k];
        const v = this.a;
        const w = this[k];
        switch (this.a) {
          case 1:
            return 1;
        }
        return [
          this.a + 1,
          1 + this.a,
          this.a < 3,
          this.a === 1,
          -this.a,
          this[k] * 2,
          Math.max(this[k], 1),
          [this.a],
          { p: this.a },
          b,
          n,
          v,
          w,
        ];
      }
    }
    return "no";
  }
  values(): unknown {
    if (this instanceof Other) {
      if (this instanceof Third) {
        const o = this as Other & Third;
        const spread: Array<number | string> = [...[this.a], ...[this.t]];
        return [o.t, take(this), spread];
      }
    }
    return "no";
  }
  patterns(): number {
    if (this instanceof Other) {
      const { j, t } = this;
      let a: never;
      let c = 0;
      ({ j: a, c } = this);
      return t + c + (j ? 1 : 0) + (a ? 1 : 0);
    }
    return 4;
  }
  writes(): number {
    if (this instanceof Other) {
      if (this instanceof Third) {
        this.a ??= this.a;
        this.c = 9;
        return this.c;
      }
    }
    return this.c;
  }
  arms(): unknown {
    if (this instanceof Other) {
      if (this instanceof Third) {
        delete this.o;
        const t: number = this.tag`x`;
        for (; this.a; ) {
          break;
        }
        do {} while (this.a);
        return [
          delete this.o,
          this.tag`x`,
          size(<never>this.a),
          t,
          size(this.a!),
          void this.a,
        ];
      }
    }
    return 9;
  }
  comma(): unknown {
    if (this instanceof Other && "z" in this) {
      return (size(1), this).t;
    }
    return 8;
  }
}
function main(): number {
  const c = new C();
  check(c.operands("a") === "no", 1);
  check(c.values() === "no", 2);
  check(c.patterns() === 4, 3);
  check(c.writes() === 3 && c.c === 3, 4);
  check(c.comma() === 8, 6);
  check(c.arms() === 9, 7);
  return failed;
}
