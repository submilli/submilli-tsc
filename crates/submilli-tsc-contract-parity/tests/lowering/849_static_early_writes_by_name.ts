// result: 7
// console: r40s9r40s41s41|outer
// A static field that redeclares a base's static accessor, written by its
// class's name inside its body before its initializer has run (I-423,
// INT-121): JavaScript's `[[Set]]` through the class runs the base's
// setter on it, and a read runs the getter, for `=`, a compound
// assignment and `++` alike; outside the body the class's name is its
// outer binding, not yet initialized there (I-425); once the initializer
// has run, the class's own field holds the value written.
let log = "";
class B {
  static get k(): number {
    return 40;
  }
  static set k(v: number) {
    log += "s" + v;
  }
}
function outside(): void {
  try {
    D.k = 1;
  } catch (e) {
    log += e instanceof ReferenceError ? "|outer" : "|other";
  }
}
class D extends B {
  static e: number = (D.peek(), 0);
  static override k: number = 5;
  static peek(): void {
    log += "r" + D.k;
    D.k = 9;
    log += "r" + D.k;
    D.k += 1;
    D.k++;
    outside();
  }
}
function main(): number {
  D.k = 7;
  console.log(log);
  return D.k;
}
