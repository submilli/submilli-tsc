// throws: TypeError: 3
// A failing run after a member of an element by a key of a type parameter
// (INT-080, I-370).
class Q { x = 1; m(): number { return this.x + 1; } }
class P { a = new Q(); b = new Q(); }
function t<K extends "a" | "b">(p: P, k: K): number { return p[k].x + p[k].m(); }
function main(): number { throw new TypeError(String(t(new P(), "b"))); }
