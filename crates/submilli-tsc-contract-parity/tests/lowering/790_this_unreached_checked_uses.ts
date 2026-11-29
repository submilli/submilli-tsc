// result: 0
// The uses of a `this` narrowed in a branch no value reaches that no
// class's view types (INT-093, I-449, I-471): a member two classes declare
// at two types (TypeScript's `never`) as an operator's operand, a `switch`'s
// value, an element, a property, in places of other types and with no
// place; a key's read into a place of `number`; a pattern name of two
// types; a value of a class's place and of the intersection's cast;
// writes (logical ones too); and a generic class's members TypeScript
// types by `any` type arguments read into places of other types, called
// with arguments TypeScript types `any`, written, and its value and
// pattern in places of other types; conditions and a comma's value;
// each arm of a use's walk (`delete`, updates, a tagged template, `!`,
// `<T>`, a `for`'s and a `do`'s condition, `void`).
// JavaScript never takes the branches: the methods return what follows
// them, and the instances keep their fields.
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
class Box<T extends string> {
  a!: T;
  k: T[] = [];
  n = 1;
  o?: { p: T };
  tag(s: readonly string[]): T {
    return this.a;
  }
  get(): T | undefined {
    return this.k[0];
  }
}
function shape(b: { k: number[] }): number {
  return b.k.length;
}
function size(n: number): number {
  return n;
}
class C {
  c = 3;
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
        this.a++;
        this.a ??= this.a;
        this.c = 9;
        return this.c;
      }
    }
    return this.c;
  }
  generic(): unknown {
    if (this instanceof Box) {
      const n: number = this.a;
      this.a = 5;
      this.k.length = 0;
      this.k.push("q");
      const { k }: { k: number[] } = this;
      const b: Box<"q"> = this;
      if (this.a) {
        return 1;
      }
      let value: unknown = 0;
      value = this.get();
      value = String(this.a);
      value = this.k.indexOf(5);
      value = this.k.join(",");
      value = shape(this);
      value = size(this.a);
      value = this.a.length;
      value = this.get() ?? 0;
      value = typeof this.a;
      value = `${this.a}`;
      value = n;
      value = k;
      value = b;
      return value;
    }
    return 7;
  }
  arms(): unknown {
    if (this instanceof Other) {
      if (this instanceof Third) {
        delete this.o;
        --this.a;
        const t: number = this.tag`x`;
        return [delete this.o, this.a--, this.tag`x`, size(<never>this.a), t];
      }
    }
    if (this instanceof Box) {
      delete this.o;
      for (; this.a; ) {
        break;
      }
      do {} while (this.a);
      let value: unknown = 0;
      value = delete this.o;
      value = this.tag`x`;
      value = size(this.a!);
      value = void this.a;
      return value;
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
  check(c.generic() === 7, 5);
  check(c.comma() === 8, 6);
  check(c.arms() === 9, 7);
  return failed;
}
