// Decorators, accessors of each kind, and class members' modifiers.
function logged<T extends (...args: never[]) => unknown>(f: T, context: ClassMethodDecoratorContext): T { return f; }
const sealed = (made: unknown, _: unknown): void => { void made; };
@sealed class Counter<T = number> {
  static readonly #all: Counter[] = [];
  static { this.#all.push(new Counter()); }
  accessor level = 1;
  private _n = 0;
  constructor(readonly start: number = 0, protected other?: T) {}
  @logged up(@sealed by: number): number { return (this._n += by); }
  get n(): number { return this._n; }
  set n(to) { this._n = to; }
  static get all(): readonly Counter[] { return Counter.#all; }
  ["computed" + 1](): void {}
  "quoted-name"?: string;
  42 = "forty-two";
}
const held = { _v: 1, get v() { return this._v; }, set v(x: number) { this._v = x; }, async f() {}, *g() { yield 1; } };
function main(): number { const c = new Counter(1); c.n = c.up(2); held.v = c.level; return c.n + held.v; }
