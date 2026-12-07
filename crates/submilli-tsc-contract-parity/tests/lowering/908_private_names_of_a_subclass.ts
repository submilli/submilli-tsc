// result: 0
// console: 1 222 102 102 102
// A subclass's private names of its base's text (INT-130): each class's
// own member, the one of the class whose body the access is in.
class A {
  #x = 1;
  #m(): number { return 1; }
  get #g(): number { return 100; }
  readA(o: A): number { return o.#x + o.#m() + o.#g; }
  readB(o: B): number { return o.#x + o.#m() + o.#g; }
  t(): number { return this.#m(); }
}
class B extends A {
  #x = 20;
  #m(): number { return 2; }
  get #g(): number { return 200; }
  u(): number { return this.#x + this.#m() + this.#g; }
}
function main(): number {
  const b = new B();
  console.log(b.t(), b.u(), new A().readA(b), new A().readB(b), new A().readA(new A()));
  return 0;
}
