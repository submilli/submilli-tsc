// result: 0
// A static a subclass redeclares at another type, reached through `this`
// of a base's static member run on the subclass (INT-074, I-352): the read
// held at the checker's type, which the back end converts as it does an
// argument (D-492): a function's value, an object of more fields, an
// array, an interface's instance, an enum's member, a method read as a
// value at another signature, a method's call over a field of a function's
// type, a getter's narrower result, a generic method redeclared at its
// signature (related as TypeScript relates signatures, called with the
// checker's type arguments where identical), a method over a generic
// function's field and over an intersection's function; the array and the
// object stay the subclass's own values (a write through the view is seen
// by the class).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface I {
  a: number;
}
interface J extends I {
  b: number;
}
enum E {
  X,
  Y,
}
class B {
  static k: () => string | number = (): string | number => "x";
  static o: { a: number; b?: string } = { a: 1 };
  static xs: (string | number)[] = ["a"];
  static i: I = { a: 1 };
  static e: E = E.X;
  static f(): string | number {
    return "f";
  }
  static g: () => string | number = (): string | number => "g";
  static get p(): string | number {
    return "p";
  }
  static callK(): string | number {
    return this.k();
  }
  static objectA(): number {
    return this.o.a + (this.o.b === undefined ? 0 : this.o.b.length);
  }
  static push(): number {
    this.xs.push(9);
    return this.xs.length;
  }
  static first(): string | number {
    return this.xs[0];
  }
  static interfaceA(): number {
    this.i.a = this.i.a + 10;
    return this.i.a;
  }
  static enumValue(): number {
    return this.e;
  }
  static method(): () => string | number {
    return this.f;
  }
  static callG(): string | number {
    return this.g();
  }
  static getP(): string | number {
    return this.p;
  }
}
class GK {
  static s<U>(x: U): number {
    return 1;
  }
  static run(): number {
    return this.s("a");
  }
}
class GL extends GK {
  static s<V>(x: V): number {
    return 100;
  }
}
class GR {
  static s<U>(x: U): U {
    return x;
  }
  static run(): number {
    return this.s(5);
  }
  static f: <T>(x: T) => T = <T>(x: T): T => x;
  static g: ((x: number) => number) & { tag?: string } = (x: number): number => x;
  static callF(): number {
    return this.f(3);
  }
  static callG(): number {
    return this.g(3);
  }
}
class GS extends GR {
  static s<V>(x: V): V {
    return x;
  }
  static f<W>(x: W): W {
    return x;
  }
  static g(x: number): number {
    return x + 1;
  }
}
class D extends B {
  static k = (): number => 2;
  static o: { a: number; b: string } = { a: 2, b: "xyz" };
  static xs: number[] = [1, 2, 3];
  static i: J = { a: 2, b: 3 };
  static e: E.Y = E.Y;
  static f(): number {
    return 4;
  }
  static g(): number {
    return 5;
  }
  static get p(): number {
    return 6;
  }
}
function main(): number {
  check(D.callK() === 2 && B.callK() === "x", 1);
  check(D.objectA() === 5 && B.objectA() === 1, 2);
  check(D.push() === 4 && D.xs.length === 4 && D.xs[3] === 9, 3);
  check(B.push() === 2 && D.first() === 1 && B.first() === "a", 4);
  check(D.interfaceA() === 12 && D.i.b === 3 && D.i.a === 12, 5);
  check(D.enumValue() === 1 && B.enumValue() === 0, 6);
  check(D.method()() === 4 && B.method()() === "f", 7);
  check(D.callG() === 5 && B.callG() === "g", 8);
  check(D.getP() === 6 && B.getP() === "p", 9);
  check(GL.run() === 100 && GK.run() === 1, 10);
  check(GS.run() === 5 && GS.callF() === 3 && GS.callG() === 4 && GR.callG() === 3, 11);
  return failed;
}
