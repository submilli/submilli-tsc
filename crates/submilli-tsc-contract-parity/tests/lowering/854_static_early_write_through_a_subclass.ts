// result: p|5|3
// A write by a subclass's name to a static its base redeclares over an
// inherited accessor (I-423, INT-121): `E.k = 3` after `D` is defined
// writes through `E`, which inherits `D`'s own data property, so it
// defines `E`'s own property and runs no setter (`D.k` stays `5`); `D`'s
// own setter over `B`'s accessor is for writes through `D` alone.
let log = "";
class B {
  static get k(): number {
    return 40;
  }
  static set k(v: number) {
    log += "s" + v;
  }
}
class D extends B {
  static e: number = (D.peek(), 0);
  static override k: number = 5;
  static peek(): void {
    log += "p";
  }
  static putE(): void {
    E.k = 3;
  }
}
class E extends D {}
function main(): string {
  D.putE();
  return log + "|" + D.k + "|" + E.k;
}
