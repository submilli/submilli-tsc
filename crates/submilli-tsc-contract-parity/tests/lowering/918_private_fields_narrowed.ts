// result: 0
// console: -1
// console: 3 2
// Private fields narrowed by a test (INT-130): `!== undefined` and
// `typeof`.
class C {
  #v: string | undefined = undefined;
  #w: number | string = 1;
  set(s: string): void { this.#v = s; }
  len(): number { if (this.#v !== undefined) { return this.#v.length; } return -1; }
  w(): string { if (typeof this.#w === "number") return (this.#w + 1).toString(); return this.#w; }
}
function main(): number { const c = new C(); console.log(c.len()); c.set("abc"); console.log(c.len(), c.w()); return 0; }
