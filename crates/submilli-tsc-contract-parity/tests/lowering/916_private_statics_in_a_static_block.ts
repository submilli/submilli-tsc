// result: 0
// console: 21
// Private statics in a static block and a field's initializer (INT-130).
class C {
  static #s = 1;
  static #t: number = 0;
  static { C.#t = C.#s + 1; }
  #i = C.#s;
  static get(): number { return C.#t * 10 + new C().#i; }
}
function main(): number { console.log(C.get()); return 0; }
