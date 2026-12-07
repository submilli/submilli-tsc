// result: 0
// console: 11,11,s,4,6,2,2,2,3,11
// Private methods (INT-130): on `this` and another instance, generic,
// optional, defaulted and rest parameters, a spread, an optional call.
class C {
  bias = 1;
  #m(): number { return 10 + this.bias; }
  #id<T>(v: T): T { return v; }
  #opt(n?: number): number { return (n ?? 5) + this.bias; }
  #def(n: number = 2): number { return n; }
  #rest(...xs: number[]): number { return xs.length; }
  run(other: C): string {
    const xs = [1, 2, 3];
    return [this.#m(), other.#m(), this.#id<string>("s"), this.#id(4), this.#opt(), this.#opt(1), this.#def(), this.#rest(1, 2), this.#rest(...xs), this.#m?.()].join(",");
  }
}
function main(): number { console.log(new C().run(new C())); return 0; }
