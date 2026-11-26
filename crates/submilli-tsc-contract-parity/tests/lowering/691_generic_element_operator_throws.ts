// throws: TypeError: 11
// A failing run after arithmetic on an element by a key of a type
// parameter (INT-080, I-364).
class S { x = 1; add<K extends "x">(k: K): number { return this[k] + 10; } }
function main(): number { throw new TypeError(String(new S().add("x"))); }
