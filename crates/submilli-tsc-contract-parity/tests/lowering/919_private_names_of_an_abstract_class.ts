// result: 0
// console: 11
// Private names of an abstract class and its subclass's of the same text
// (INT-130).
abstract class A { #x = 1; abstract n(): number; total(): number { return this.#x + this.n(); } }
class B extends A { #x = 10; n(): number { return this.#x; } }
function main(): number { console.log(new B().total()); return 0; }
