// result: 0
// A static a subclass redeclares at another type, reached through `this`
// of a base's static member run on the subclass (INT-069, D-435): a read
// of a narrower type is viewed at the base's (a literal, a member of a
// union a dispatch reads, a subclass's instance); a parameter of a wider
// type takes the base's argument; a field over a method and an accessor
// over a field of one type are the subclass's.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Animal {
  static readonly sound: string = "...";
  static speak(): string {
    return this.sound + "!";
  }
  static size(): number {
    return this.sound.length;
  }
}
class Dog extends Animal {
  static readonly sound = "woof";
}
class U {
  static v: string | number = "abc";
  static text(): string {
    return this.v.toString();
  }
  static double(): number {
    const v = this.v;
    return typeof v === "number" ? v * 2 : v.length;
  }
}
class N extends U {
  static v: number = 21;
}
class Shape {
  static make(): Shape {
    return new Shape();
  }
  static pair(): Shape[] {
    return [this.make(), this.make()];
  }
  tag(): number {
    return 1;
  }
}
class Square extends Shape {
  static make(): Square {
    return new Square();
  }
  tag(): number {
    return 2;
  }
}
class W {
  static k(x: string): number {
    return x.length;
  }
  static m(): number {
    return this.k("abc");
  }
}
class Wide extends W {
  static k(x: string | number): number {
    return typeof x === "string" ? 100 : 7;
  }
}
class M {
  static k(): number {
    return 1;
  }
  static m(): number {
    return this.k() * 10;
  }
}
class MF extends M {
  static k = (): number => 2;
}
class F {
  static s: number = 1;
  static get(): number {
    return this.s;
  }
  static put(v: number): void {
    this.s = v;
  }
}
class FA extends F {
  static n: number = 0;
  static get s(): number {
    return FA.n + 100;
  }
  static set s(v: number) {
    FA.n = v;
  }
}
function main(): number {
  check(Animal.speak() === "...!" && Dog.speak() === "woof!", 1);
  check(Dog.size() === 4, 2);
  check(U.text() === "abc" && N.text() === "21", 3);
  check(U.double() === 3 && N.double() === 42, 4);
  check(Square.pair()[1].tag() === 2 && Shape.pair()[0].tag() === 1, 5);
  check(W.m() === 3 && Wide.m() === 100, 6);
  check(M.m() === 10 && MF.m() === 20, 7);
  FA.put(5);
  check(FA.get() === 105 && F.get() === 1 && FA.n === 5, 8);
  return failed;
}
