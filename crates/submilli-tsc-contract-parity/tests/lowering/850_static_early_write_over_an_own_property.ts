// result: 69
// console: c9r9e3
// A static field written before its initializer has run, below a class
// whose own property stands over a base's static accessor (I-423,
// INT-121): `E` has none until `B.put` run on it defines one through
// `super`, so `F`'s early write runs `C`'s setter on `F` and its read
// `C`'s getter; after `F`'s initializer, `F`'s own field holds its values.
let log = "";
class A {
  static s: number = 1;
}
class B extends A {
  static put(v: number): void {
    super.s = v;
  }
}
class C extends B {
  static k: number = 7;
  static get s(): number {
    return C.k;
  }
  static set s(v: number) {
    log += "c" + v;
    C.k = v;
  }
}
class E extends C {}
class F extends E {
  static e: number = (F.go(), 0);
  static override s: number = 50;
  static go(): void {
    F.s = 9;
    log += "r" + F.s;
  }
}
function main(): number {
  E.put(3);
  log += "e" + E.s;
  F.s = 60;
  console.log(log);
  return F.s + C.k;
}
