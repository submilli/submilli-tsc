// result: 0
// A class's `private` members read and called on another instance of the
// class, a getter, and `delete` of an optional field (CD-009's
// `DeleteField` of a class's instance) (INT-024, D-414).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Secret {
  private code: number;
  constructor(code: number) { this.code = code; }
  private peek(): number { return this.code; }
  same(other: Secret): boolean { return other.peek() === this.peek(); }
  get doubled(): number { return this.code * 2; }
}
class Opt {
  a?: number;
  b: number = 2;
}
function main(): number {
  const a = new Secret(1);
  check(a.same(new Secret(1)) && !a.same(new Secret(2)), 1);
  check(a.doubled === 2, 2);
  const o = new Opt();
  o.a = 5;
  check(delete o.a && o.a === undefined, 3);
  return failed;
}
