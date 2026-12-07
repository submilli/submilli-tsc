// result: 0
// console: 2 3 false
// A private static auto-accessor (INT-130): compounded, read and
// brand-checked.
class A { static accessor #s = 1; static bump(): number { A.#s += 1; return A.#s; } static has(o: object): boolean { return #s in o; } }
function main(): number { console.log(A.bump(), A.bump(), A.has(new A())); return 0; }
