// throws: TypeError
// A `!` call of a member some classes have as a method and others not, on
// a value whose property holds no function (INT-084, D-502, I-375): the
// `!` asserts it present and throws a `TypeError` (O-42; JavaScript throws
// one at the call).
class A {
  m?(): number {
    return 1;
  }
}
class B {
  m?: () => number;
}
function call(u: A | B): number {
  return u.m!();
}
function main(): number {
  return call(new A()) + call(new B());
}
