// result: 0
// Writes through `this` of a static member's copy (INT-069, D-435): a
// destructuring assignment's targets, logical assignments, a key of
// several names, `++` of a static each class owns since the write, and a
// write of a static the running class redeclares at its own type; each in
// the member's own body and in a subclass's copy.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class B {
  static s: number = 1;
  static t: number = 2;
  static v: number | undefined = undefined;
  static n: number = 1;
  static swap(): void {
    [this.s, this.t] = [this.t, this.s];
  }
  static fill(): number {
    this.v ??= 7;
    this.v ||= 9;
    this.v &&= this.v + 1;
    return this.v;
  }
  static put(k: "s" | "t", value: number): void {
    this[k] = value;
  }
  static inc(): number {
    return ++this.n;
  }
}
class D extends B {}
class R extends B {
  static s: number = 30;
  static set(value: number): void {
    this.s = value;
  }
}
class RR extends R {}
function main(): number {
  D.swap();
  check(D.s === 2 && D.t === 1 && B.s === 1 && B.t === 2, 1);
  check(D.fill() === 8 && B.v === undefined, 2);
  check(B.fill() === 8 && B.v === 8, 3);
  D.put("s", 7);
  D.put("t", 8);
  check(D.s === 7 && D.t === 8 && B.s === 1, 4);
  check(D.inc() === 2 && D.inc() === 3 && B.inc() === 2 && D.n === 3, 5);
  R.swap();
  check(R.s === 2 && R.t === 30 && B.t === 2, 6);
  RR.set(40);
  check(RR.s === 40 && R.s === 2, 7);
  return failed;
}
