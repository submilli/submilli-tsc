// result: 4,4,4
// An accessor that implements an abstract property (INT-070, CD-022 (4),
// CD-023) over a base's method of the name: JavaScript finds the
// accessor on the subclass's prototype first, through every type.
// Upstream defect, row `accessor-over-method` (I-391, SUB-2505): the back
// end finds the base's method.
class A {
  m(): number {
    return 1;
  }
}
abstract class B extends A {
  // (PRF-020, D-933) readonly: `D` implements it by a getter alone, which a
  // writable property's view rejects (`readonly-member-view`).
  abstract readonly m: () => number;
}
class D extends B {
  get m(): () => number {
    return (): number => 4;
  }
}
function main(): string {
  const d = new D();
  const b: B = d;
  const a: A = d;
  return [String(d.m()), String(b.m()), String(a.m())].join(",");
}
