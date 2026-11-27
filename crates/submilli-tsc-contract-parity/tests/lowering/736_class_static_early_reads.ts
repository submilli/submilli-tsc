// result: 0
// A redeclared static field read before its own initializer has run
// (INT-074, I-354): JavaScript reads the inherited static until then (a
// base's field, an accessor run on the class, a method's function),
// through `this` of a copy, `super`, and the class's name, and the class's
// own from its initializer on; a subclass reads it after.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum E {
  X,
  Y,
}
class B {
  static s: number = 1;
  static e: E = E.X;
  static read(): number {
    return this.s;
  }
  static get g(): number {
    return 40;
  }
  static readG(): number {
    return this.g;
  }
}
class D extends B {
  static x: number = this.read();
  static y: number = D.k();
  static z: number = super.read();
  static s: number = 5;
  static w: number = this.read();
  static e: E.Y = E.Y;
  static k(): number {
    return D.s;
  }
}
class G extends B {
  static a: number = G.readG();
  static g: number = 3;
}
class H extends D {}
class M {
  static f(): number {
    return 1;
  }
}
class N extends M {
  static x: number = N.k();
  static f = (): number => 2;
  static k(): number {
    return N.f();
  }
}
function main(): number {
  check(D.x === 1 && D.y === 1 && D.z === 1, 1);
  check(D.s === 5 && D.w === 5 && D.read() === 5 && B.read() === 1, 2);
  check(G.a === 40 && G.g === 3 && G.readG() === 3, 3);
  check(H.s === 5 && H.read() === 5 && D.e === E.Y, 4);
  check(N.x === 1 && N.f() === 2 && N.k() === 2, 5);
  return failed;
}
