// result: <E1: x>|t(TypeError: y)|w(Error: boom)|B:[object Object]
// `super.toString()` through a base of the global scope (INT-070, CD-021
// (c)): `Error.prototype.toString` run on the instance (its `name` and
// `message`), through a class of the script between, and of a
// `TypeError`; a chain of the script's classes alone reads
// `Object.prototype`'s.
class E1 extends Error {
  constructor(m: string) {
    super(m);
    this.name = "E1";
  }
}
class E2 extends E1 {
  override toString(): string {
    return "<" + super.toString() + ">";
  }
}
class T extends TypeError {
  override toString(): string {
    return "t(" + super.toString() + ")";
  }
}
class W extends Error {
  override toString(): string {
    return "w(" + super.toString() + ")";
  }
}
class A {}
class B extends A {
  override toString(): string {
    return "B:" + super.toString();
  }
}
function main(): string {
  return [String(new E2("x")), new T("y").toString(), `${new W("boom")}`, String(new B())].join("|");
}
