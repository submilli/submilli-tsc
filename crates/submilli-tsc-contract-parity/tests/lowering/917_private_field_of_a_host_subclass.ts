// result: 0
// console: 2 2 true
// A private field of a subclass of a class the host makes the objects of
// (INT-130).
class M extends Map<string, number> { #count = 0; bump(k: string): number { this.#count++; this.set(k, this.#count); return this.get(k) ?? 0; } }
function main(): number { const m = new M(); m.bump("a"); console.log(m.bump("b"), m.size, m.has("a")); return 0; }
