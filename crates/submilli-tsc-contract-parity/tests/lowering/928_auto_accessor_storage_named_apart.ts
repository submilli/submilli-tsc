// result: 0
// console: 2 5
// An auto-accessor beside a private name of its storage's name (INT-130):
// the storage is named apart, and each keeps its value.
class A { accessor x = 1; #x_accessor_storage = 5; get s(): number { return this.#x_accessor_storage; } }
function main(): number { const a = new A(); a.x = 2; console.log(a.x, a.s); return 0; }
