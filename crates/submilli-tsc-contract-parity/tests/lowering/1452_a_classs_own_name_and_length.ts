// result: 0
// A class's own `name` and `length` (INT-098, I-661, D-1781): JavaScript
// gives every class its own, which a base's static of the name does not
// reach through a subclass: read by the class's name, by a key, by the
// `this` and the `super` of a static member and through its accessor; a
// write of one is a `TypeError`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class A {
  static name = "a";
  static length = 5;
  static get text(): string { return this.name + this.length; }
  static keyed(): string { return `${this["name"]}`; }
  static rename(): void { this.name = "z"; }
}
class B extends A {
  constructor(public x: number, y?: number, z = 1, w = 2) { super(); }
  static above(): string { return super.name; }
}
class C extends B {
  static name = "c";
  static above(): string { return super.name; }
}
class D extends C {
  static below(): string { return super.text; }
}
class Get {
  static get name(): string { return "get"; }
  static get length(): number { return 3; }
}
class Set1 extends Get {}
class Get2 {
  static get name(): string { return "get"; }
  static set name(value: string) { early.push(value); }
  static length = 4;
}
class Method {
  static length(): number { return 7; }
  static tag = "t";
}
class Mine extends Method {}
function throws(f: () => void): boolean {
  try {
    f();
    return false;
  } catch (e) {
    return e instanceof TypeError;
  }
}
// Held at a type that takes it among others, and used before the class is
// defined, which is JavaScript's `ReferenceError`, a write's too.
class Maybe {
  static name: string | undefined = "a";
  static length: number | null = null;
  static upper(): string { return this.name?.toUpperCase() ?? "none"; }
}
class Known extends Maybe {
  constructor(public x: number) { super(); }
}
class Under extends Known {
  static above(): string { return `${super.name?.length}${super.name}`; }
}
class Any1 {
  static name: {} = 3;
  static text(): string { return `${this.name}`; }
}
class Any2 extends Any1 {}
const early: string[] = [];
function record(f: () => string): void {
  try {
    early.push(f());
  } catch (e) {
    early.push(e instanceof ReferenceError ? "early" : e instanceof TypeError ? "type" : "other");
  }
}
function uses(): void {
  record(() => Late.name);
  record(() => `${Late.length}`);
  record(() => { Late.name = "x"; return "written"; });
  record(() => `${LateMaybe.name?.length}`);
}
uses();
class Late extends Get2 {}
class LateMaybe extends Maybe {}
uses();
function main(): number {
  check(A.name === "a" && A.length === 5, 1);
  check(B.name === "B" && B.length === 2, 2);
  check(C.name === "c" && C.length === 0, 3);
  check(D.name === "D" && D.length === 0, 4);
  check(A.text === "a5" && B.text === "B2" && C.text === "c0" && D.text === "D0", 5);
  check(A.keyed() + B.keyed() + C.keyed() + D.keyed() === "aBcD", 6);
  check(B.above() === "a" && C.above() === "B" && D.below() === "D0", 7);
  check(Get.name + Set1.name === "getSet1" && Get.length + Set1.length === 3, 8);
  check(Method.length() === 7 && Mine.tag === "t", 9);
  check(`${B?.name.length} ${typeof B.name} ${(B).name}` === "1 string B", 10);
  check(throws(() => { B.name = "x"; }), 11);
  check(throws(() => { B.name += "x"; }), 12);
  check(throws(() => { B.length++; }), 13);
  check(throws(() => { B["name"] = "x"; }), 14);
  check(throws(() => { B.rename(); }), 15);
  check(B.name === "B" && A.name === "a", 16);
  A.rename();
  check(B.name === "B" && A.name === "z" && C.name === "c", 17);
  check([Known.name?.length, Known.name?.[0], Known["name"]?.toUpperCase(), (Known.name)?.length].join() === "5,K,KNOWN,5", 18);
  check(Maybe.upper() + Known.upper() + Under.upper() === "AKNOWNUNDER" && Under.above() === "5Known", 19);
  check(Maybe.length === null && Known.length === 1 && Known.length?.toFixed(1) === "1.0", 20);
  check((Known.name ?? "z") + (Known.name === undefined ? "u" : Known.name.length) === "Known5", 21);
  check(Any1.text() + Any2.text() + `${Any2.name}` === "3Any2Any2", 22);
  check(early.join() === "early,early,early,early,Late,0,type,9", 23);
  return failed;
}
