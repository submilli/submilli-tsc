// result: true|11|3|2
// An override with more parameters than the method it overrides: a
// default, and a rest parameter over two fixed ones (row
// `override-extra-parameters`, SUB-2488, I-327: the back end stopped the
// compile until `465e9495`, INT-091's re-pin). JavaScript calls the
// override with the arguments given.
class A {
  m(x: number): number {
    return x;
  }
}
class B extends A {
  m(x: number, y: number = 10): number {
    return x + y;
  }
}
class C {
  m(x: number, y: number): number {
    return x * y;
  }
}
class D extends C {
  m(...xs: number[]): number {
    return xs.length;
  }
}
function main(): string {
  const b = new B();
  const d = new D();
  return [b instanceof A, (b as A).m(1), b.m(1, 2), (d as C).m(4, 5)].join("|");
}
