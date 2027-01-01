// result: 0
// console: 3,4,7,8
// Private fields as the targets of patterns (INT-130): array and object
// assignment patterns, and `for…of`'s target.
class C {
  #a = 0;
  #b = 0;
  run(): string {
    [this.#a, this.#b] = [1, 2];
    ({ x: this.#a, y: this.#b } = { x: 3, y: 4 });
    const r: string[] = [String(this.#a), String(this.#b)];
    for (this.#a of [7, 8]) r.push(String(this.#a));
    return r.join(",");
  }
}
function main(): number { console.log(new C().run()); return 0; }
