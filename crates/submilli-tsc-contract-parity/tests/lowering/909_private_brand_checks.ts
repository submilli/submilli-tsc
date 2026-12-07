// result: 0
// console: true true false true false true false false
// console: 1 -1 -1 true
// Brand checks (INT-130): `#x in o` of a field, a method and an accessor,
// an instance of a subclass, narrowing; of a private static, the class
// itself (`#s in this` of a static method through a subclass).
class C {
  #x = 1;
  #m(): void {}
  get #g(): number { return 1; }
  static #s = 1;
  static isX(o: object): boolean { return #x in o; }
  static isM(o: object): boolean { return #m in o; }
  static isG(o: object): boolean { return #g in o; }
  static isS(o: object): boolean { return #s in o; }
  static selfS(): boolean { return #s in this; }
  static read(o: unknown): number { if (typeof o === "object" && o !== null && #x in o) { return o.#x; } return -1; }
  static notIn(o: object): boolean { return !(#x in o); }
}
class D extends C {}
function main(): number {
  console.log(C.isX(new C()), C.isX(new D()), C.isX({}), C.isM(new D()), C.isG({}), C.selfS(), D.selfS(), C.isS(new C()));
  console.log(C.read(new D()), C.read(5), C.read({ x: 1 }), C.notIn({}));
  return 0;
}
