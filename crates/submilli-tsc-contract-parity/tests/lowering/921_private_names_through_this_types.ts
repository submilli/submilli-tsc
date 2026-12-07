// result: 0
// console: 1 true
// Private names read on a value of the `this` type (INT-130).
class A { #x = 1; me(): this { return this; } read(): number { return this.me().#x; } eq(o: this): boolean { return o.#x === this.#x; } }
class B extends A {}
function main(): number { const b = new B(); console.log(b.read(), b.eq(b)); return 0; }
