// result: 1
// A static field redeclared at a bigint literal type, read before its
// initializer (I-422, INT-121): JavaScript reads the base's static, `1n`,
// a value of the field's type, so O-163's check passes it. The getter's
// checked cast to `1n | 2n` fails on the back end at the contract pin, an
// upstream defect (I-305, SUB-2464, row `cast-bigint-literal`): the
// ledger holds its failure.
class B {
  static s: bigint = 1n;
}
class D extends B {
  static x: number = D.k();
  static override s: 1n | 2n = 1n;
  static k(): number {
    const v = D.s;
    return v === 1n ? 1 : 0;
  }
}
function main(): number {
  return D.x;
}
