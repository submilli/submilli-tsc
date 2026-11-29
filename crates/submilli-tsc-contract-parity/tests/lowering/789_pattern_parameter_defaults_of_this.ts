// result: 0
// A pattern parameter whose default is a narrowed `this` (INT-090,
// I-472): of a subclass's instance, under `satisfies` and `!`, after two
// `in` guards; and of a `this` in a branch no value reaches, of one
// candidate's names or of several's. Each default read off the instance
// it is viewed as; an argument passed instead; an annotated parameter, of
// its annotation's values, given an object (review round 3).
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
}
class C {
  j = 2;
  a = 1;
  sub(): number {
    if (this instanceof Sub) {
      const g = ({ s } = this) => s;
      const h = ({ s, j } = this satisfies Sub) => s + j;
      return g() * 100 + h() * 10 + g(this);
    }
    return 7;
  }
  annotated(): number {
    if (this instanceof Sub) {
      const g = ({ s }: { s: number } = this) => s;
      const h = ({ s, j }: { s: number; j: number } = this) => s + j;
      return g({ s: 40 }) + g() + h({ s: 7, j: 8 }) + h();
    }
    return 7;
  }
  guarded(): string {
    if ("y" in this && "q" in this) {
      const g = ({ a, y } = this!) => String(a) + String(y);
      return g();
    }
    return "3";
  }
  unreached(): number {
    if (this instanceof Other) {
      const g = ({ k } = this) => k;
      const h = ({ j, k } = this) => j + k;
      return g() + h();
    }
    return 5;
  }
}
class Sub extends C {
  s = 4;
  y = 5;
  q = 6;
}
function main(): number {
  const c = new C();
  check(c.sub() === 7 && c.guarded() === "3" && c.unreached() === 5, 1);
  const d = new Sub();
  check(d.sub() === 464, 2);
  check(d.guarded() === "15", 3);
  check(d.unreached() === 5, 4);
  check(d.annotated() === 65 && c.annotated() === 7, 5);
  return failed;
}
