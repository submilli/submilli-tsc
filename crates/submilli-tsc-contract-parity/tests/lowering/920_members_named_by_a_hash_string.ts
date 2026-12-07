// result: 0
// console: 6 {"#x":5,"y":1} 3
// A member named by a string that begins with `#` (INT-130): a property
// of the instance, which a private name is not.
class C { "#x" = 5; y = 1; read(): number { return this["#x"] + this.y; } }
class D { #x = 1; "y" = 2; read(): number { return this.#x + this["y"]; } }
function main(): number { console.log(new C().read(), JSON.stringify(new C()), new D().read()); return 0; }
