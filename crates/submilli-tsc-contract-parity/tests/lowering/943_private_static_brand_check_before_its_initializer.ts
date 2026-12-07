// result: false true
// A brand check of a private static (`#s in this`) in a function a static
// initializer calls before the private static's own initializer has run
// (INT-130, the behavior review's round 2): JavaScript gives `false`, the
// class has no such private name yet; after it, `true`. The contract has
// no state of a class's private statics before they are defined (I-641,
// SUB-2659).
class A {
  static early: boolean = A.probe();
  static #s = 1;
  static late: boolean = A.probe();
  static probe(): boolean {
    return #s in this;
  }
}
function main(): string {
  return `${A.early} ${A.late}`;
}
