// result: 0
// console: 0,2,2,11,7,13 xy9
// A private field's updates (INT-130): prefix and postfix, compound and
// logical assignments, each value the expression gives.
class C {
  #n = 0;
  run(): string {
    const a = this.#n++;
    const b = ++this.#n;
    const c = this.#n--;
    const d = (this.#n += 10);
    const e = (this.#n = 7);
    this.#n *= 2;
    this.#n **= 1;
    this.#n -= 1;
    return [a, b, c, d, e, this.#n].join(",");
  }
}
class S {
  #s: string | undefined = undefined;
  #t: string | null = null;
  #u = 0;
  run(): string {
    this.#s ??= "x";
    this.#t ||= "y";
    this.#u &&= 5;
    this.#u ||= 9;
    return `${this.#s}${this.#t}${this.#u}`;
  }
}
function main(): number { console.log(new C().run(), new S().run()); return 0; }
