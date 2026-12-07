// result: 0
// console: 1,2,,4,e1
// console: 1,2,3,4,e1
// console: {} 0 0
// console: 0
// console: {}
// Private fields (INT-130, CD-028): initialized, assigned in the constructor,
// optional and readonly, read and written; no key, entry or JSON property of
// the instance.
class C {
  #a = 1;
  #b: number;
  #c?: number;
  readonly #d = 4;
  #e: string = "e" + this.#a;
  constructor() { this.#b = 2; }
  show(): string { return [this.#a, this.#b, this.#c, this.#d, this.#e].join(","); }
  set(): void { this.#c = 3; }
}
function main(): number {
  const c = new C();
  console.log(c.show()); c.set(); console.log(c.show());
  console.log(JSON.stringify(c), Object.keys(c).length, Object.entries(c).length);
  const keys: string[] = []; for (const k in c) keys.push(k); console.log(keys.length);
  const o: object = c; console.log(JSON.stringify({ ...o }));
  return 0;
}
