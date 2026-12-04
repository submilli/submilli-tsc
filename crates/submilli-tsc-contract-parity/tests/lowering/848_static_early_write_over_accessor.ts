// result: 5
// console: s3r40
// A static field written before its initializer has run, where it
// redeclares a base's static accessor (I-423, INT-121): JavaScript's
// `[[Set]]` through the class runs the base's setter on it and defines
// nothing, and a read there runs the getter; once the initializer has
// run, the class's own field holds its value.
let log = "";
class B {
  static get k(): number {
    return 40;
  }
  static set k(v: number) {
    log += "s" + v;
  }
  static write(v: number): void {
    this.k = v;
  }
}
class D extends B {
  static e: number = (D.write(3), D.peek());
  static override k: number = 5;
  static peek(): number {
    log += "r" + D.k;
    return 0;
  }
}
function main(): number {
  console.log(log);
  return D.k;
}
