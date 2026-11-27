// throws: TypeError
// A base's static field written through `super` in a static member run on
// a class with an accessor of the name of its own (INT-074, I-352):
// JavaScript's `[[Set]]` cannot define the class's own property over its
// accessor, and throws a `TypeError` in the strict code a class is (Node's
// message "Cannot redefine property: s"), after the written value.
let log = "";
class A {
  static s: number = 1;
}
class B extends A {
  static put(): void {
    super.s = B.note();
  }
  static note(): number {
    log += "v";
    return 3;
  }
}
class C extends B {
  static get s(): number {
    return 2;
  }
  static set s(v: number) {}
}
function main(): string {
  B.put();
  C.put();
  return log;
}
