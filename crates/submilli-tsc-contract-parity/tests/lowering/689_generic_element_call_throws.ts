// throws: TypeError: 11
// A failing run after a call of an element by a key of a type parameter
// (INT-080, I-363).
interface I { x: number; m(): number }
class D implements I { x = 2; m(): number { return this.x + 9; } }
function call<K extends "m">(c: I, k: K): number { return c[k](); }
function main(): number { throw new TypeError(String(call(new D(), "m"))); }
