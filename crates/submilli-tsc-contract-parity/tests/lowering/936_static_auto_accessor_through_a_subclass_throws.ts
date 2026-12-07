// throws: TypeError
// A static auto-accessor read through a subclass (INT-130): its getter
// reads `this`'s private storage, which the subclass has none of.
class A {
  static accessor s = 1;
}
class B extends A {}
function main(): number {
  return A.s + B.s;
}
