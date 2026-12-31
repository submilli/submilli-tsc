// result: 0
// A call of a function's value passes the arguments that are written, no more
// (I-2037, INT-459): a function of a rest parameter counts them, wherever the
// value is held and however the call reaches it, a built-in one reads the ones
// it is given, and a function that reads a parameter left out finds
// `undefined`, or its default.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
type F = (a: string, b?: number) => number;
type G = (a?: number, b?: number) => number;
function many(...xs: unknown[]): number {
  return xs.length;
}
function tail(a: string, ...xs: unknown[]): number {
  return xs.length;
}
function param(g: G): string {
  return `${g()} ${g(1)} ${g(1, 2)} ${g(undefined)}`;
}
function bound<T extends F>(f: T): number {
  return f("x");
}
function union(f: F | ((a: string, c?: boolean) => number)): number {
  return f("x");
}
function group(o: { k: 1; f: F } | { k: 2; f: (a: string, b?: string, c?: string) => number }): number {
  return o.f("x");
}
function each<T>(xs: T[], f: (x: T, i?: number) => number): number {
  let sum = 0;
  for (const x of xs) {
    sum += f(x);
  }
  return sum;
}
class S {
  static f: F = many;
  g: F = many;
  #h: F = many;
  #n = 5;
  own(): string {
    return `${this.g("x")} ${this.#h("x")}`;
  }
  // A field's function that is called on its object keeps it as `this`.
  h: (a?: number) => number = (...xs) => this.#n + xs.length;
}
interface O {
  f: F;
  g?: F;
}
let effects: string[] = [];
function note(n: number): number {
  effects.push(`${n}`);
  return n;
}
function defaulted(a: string, b: number = 7): string {
  return `${a}${b}`;
}
function optional(a: string, b?: number): string {
  return `${a}${b}`;
}
function rest(a: string, b?: number, ...c: number[]): string {
  return `${a}${b}${c.length}`;
}
function main(): number {
  const f: F = many;
  check(1, `${f("x")} ${f("x", 1)} ${f("x", undefined)}`, "1 2 2");
  check(2, param(many), "0 1 2 1");
  const partial: (a: string, b?: number, c?: number) => number = tail;
  check(3, `${partial("x")} ${partial("x", 1)} ${partial("x", 1, 2)}`, "0 1 2");
  const o: O = { f: many, g: many };
  check(4, `${o.f("x")} ${o.g?.("x")} ${o.g!("x")}`, "1 1 1");
  const fs: F[] = [many];
  const named: Record<string, F> = { k: many };
  const pair: [G] = [many];
  check(5, `${fs[0]!("x")} ${named["k"]!("x")} ${pair[0]()}`, "1 1 0");
  check(6, `${S.f("x")} ${new S().g("x")} ${new S().own()} ${new S().h()}`, "1 1 1 1 5");
  check(7, `${bound(many)} ${union(many)}`, "1 1");
  check(8, `${group({ k: 1, f: many })} ${group({ k: 2, f: many })}`, "1 1");
  check(9, `${each(["a", "b"], many)}`, "2");
  const generic: <T>(a: T, b?: T) => number = many;
  check(10, `${generic<string>("x")} ${generic(1)} ${generic(1, 2)}`, "1 1 2");
  const nothing: (a: string, b: void) => number = many;
  check(11, `${nothing("x")}`, "1");
  const make = (): G => many;
  check(12, `${make()()} ${(many as G)()} ${(fs.length > 0 ? many as G : make())()}`, "0 0 0");
  let changed: G = many;
  const later = (): number => changed();
  changed = (...xs) => xs.length + 5;
  check(13, `${later()}`, "5");
  const slice: { slice: (a?: number, b?: number) => number[] } = [1, 2, 3];
  const text: { slice: (a?: number, b?: number) => string } = "hello";
  const index: { indexOf: (x: number, from?: number) => number } = [1, 2, 1];
  check(14, `${slice.slice(1)} ${text.slice(1)} ${index.indexOf(1)}`, "2,3 ello 0");
  const number: (v?: string) => number = Number;
  check(15, `${number()} ${number(undefined)}`, "0 NaN");
  // The arguments are evaluated once each, in order.
  const counted: (a?: number, b?: number, c?: number) => number = many;
  check(16, `${counted(note(1), note(2))} ${effects.join()}`, "2 1,2");
  // A parameter left out is `undefined`, or its default.
  const texts: ((a: string, b?: number) => string)[] = [defaulted, optional, (a) => a];
  check(17, texts.map((t) => t("q")).join(), "q7,qundefined,q");
  const viewed: (a: string, b?: number) => string = rest;
  const whole: typeof rest = rest;
  check(18, `${viewed("x")} ${whole("x")} ${whole("x", 1)} ${whole("x", 1, 2)}`, "xundefined0 xundefined0 x10 x11");
  return failed;
}
