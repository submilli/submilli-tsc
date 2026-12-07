// result: 0
// console: 11 true false
// A private auto-accessor (`accessor #x`, INT-130): read, compounded and
// brand-checked.
class A { accessor #x = 1; get x(): number { return this.#x; } bump(): void { this.#x += 10; } has(o: object): boolean { return #x in o; } }
function main(): number { const a = new A(); a.bump(); console.log(a.x, a.has(a), a.has({})); return 0; }
