// result: 0
// A write into a subclass's member of a narrowed `this` through the class's
// type parameters as the subclass's `extends` gives them (INT-086, I-435):
// one type parameter named twice, and a type argument of no type
// parameter; the value is the subclass's member's type for every
// instance.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C<T, U> {
  w(v: U): string {
    if ("z" in this) {
      this.z = v;
      return String(this.z);
    }
    return "no";
  }
  first(v: T): string {
    if ("z" in this) {
      this.z = v;
      return String(this.z);
    }
    return "no";
  }
}
class E<V> extends C<V, V> {
  z: V;
  constructor(v: V) {
    super();
    this.z = v;
  }
}
class F extends C<number, number> {
  z = 1;
}
function main(): number {
  check(new E(1).w(2) === "2", 1);
  check(new E("a").first("b") === "b", 2);
  check(new F().w(3) === "3" && new F().first(4) === "4", 3);
  check(new C<number, string>().w("x") === "no", 4);
  return failed;
}
