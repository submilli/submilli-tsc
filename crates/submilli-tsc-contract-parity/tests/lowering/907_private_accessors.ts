// result: 0
// console: 10,210,2110,ro
// Private accessors (INT-130): a getter and a setter, written, compound and
// postfix, and a getter alone.
class C {
  #v = 1;
  get #x(): number { return this.#v * 10; }
  set #x(n: number) { this.#v = n; }
  get #ro(): string { return "ro"; }
  run(): string {
    const a = this.#x;
    this.#x = 2;
    this.#x += 1;
    const b = this.#x++;
    const c = this.#x;
    return [a, b, c, this.#ro].join(",");
  }
}
function main(): number { console.log(new C().run()); return 0; }
