// result: 0
// console: 3 9 10 1 7 10
// console: TypeError TypeError TypeError TypeError TypeError TypeError
// Private statics through `this` (INT-130): a field read, written and
// compounded, a method called, a getter read, in an arrow function; through
// a subclass each throws JavaScript's `TypeError` (a subclass's own `#made`
// is another member).
class S {
  static #made = 3;
  static #inc(): number { return 1; }
  static get #g(): number { return 7; }
  static read(): number { return this.#made; }
  static write(): number { this.#made = 9; return S.#made; }
  static compound(): number { this.#made += 1; return S.#made; }
  static call(): number { return this.#inc(); }
  static getter(): number { return this.#g; }
  static arrow(): number { const f = (): number => this.#made; return f(); }
}
class T extends S { static #made = 100; }
function attempt(f: () => number): string { try { return String(f()); } catch (e) { return e instanceof TypeError ? "TypeError" : "other"; } }
function main(): number {
  console.log(attempt(() => S.read()), attempt(() => S.write()), attempt(() => S.compound()), attempt(() => S.call()), attempt(() => S.getter()), attempt(() => S.arrow()));
  console.log(attempt(() => T.read()), attempt(() => T.write()), attempt(() => T.compound()), attempt(() => T.call()), attempt(() => T.getter()), attempt(() => T.arrow()));
  return 0;
}
