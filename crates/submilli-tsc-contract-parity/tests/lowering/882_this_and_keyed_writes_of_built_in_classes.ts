// result: 0
// trusts its guards: no test is of a built-in class alone
// A `this` narrowed by a type guard to a built-in class of no type
// parameters (`RegExp`, `TextEncoder`), read as it is and through a
// `const` of it (INT-123's rust review, round 8); a `this` narrowed to a
// read-only view and to an alias of a class's instance (round 9).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function isR(x: unknown): x is RegExp {
  return !(x instanceof C);
}
function isE(x: unknown): x is TextEncoder {
  return !(x instanceof C);
}
type Q = Set<number>;
function isV(x: unknown): x is ReadonlySet<number> {
  return !(x instanceof C);
}
function isQ(x: unknown): x is Q {
  return !(x instanceof C);
}
class C {
  n = 1;
  m(): number {
    const n = this.n;
    if (isR(this)) {
      return this.lastIndex;
    }
    return n;
  }
  held(): number {
    const n = this.n + 1;
    if (isR(this)) {
      const t = this;
      return t.lastIndex;
    }
    return n;
  }
  view(k: "size" | "n"): unknown {
    const n = this.n + 3;
    if (isV(this)) {
      return this[k];
    }
    if (isQ(this)) {
      return this[k];
    }
    return n;
  }
  e(): number {
    const n = this.n + 2;
    if (isE(this)) {
      return this.encode("ab").length;
    }
    return n;
  }
}
function main(): number {
  const c = new C();
  check(c.m() === 1, 1);
  check(c.held() === 2, 2);
  check(c.e() === 3, 3);
  check(c.view("n") === 4, 4);
  return failed;
}
