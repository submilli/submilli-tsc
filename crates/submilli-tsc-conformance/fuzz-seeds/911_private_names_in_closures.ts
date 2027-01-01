// result: 0
// console: 3,5,4,none
// Private names in arrow functions (INT-130): read, written and called
// through the captured `this`, and a private field of a function called.
class C {
  #n = 1;
  #m(): number { return 5; }
  #f: () => number = () => this.#n + 1;
  #g?: () => number;
  run(): string {
    const read = (): number => this.#n;
    const call = (): number => this.#m();
    const write = (v: number): void => { this.#n = v; };
    write(3);
    return [read(), call(), this.#f(), this.#g?.() ?? "none"].join(",");
  }
}
function main(): number { console.log(new C().run()); return 0; }
