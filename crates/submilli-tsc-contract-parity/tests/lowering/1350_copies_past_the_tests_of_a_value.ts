// result: 2|1|a|ab|4|5 3 7|7 m|m 2 1:2:7 9|m|n 3|3 b!
// What an `Object.assign` of a type parameter's value gives where a test
// before it keeps from the copy what the copy would lack (I-2398): arrays,
// tuples, instances, errors, functions and strings go around it, and the
// objects of fields through it. Also the repairs of the errors of row
// `object-assign-of-built-in-interface` (O-670).
interface MyErr extends Error {
  code: number;
}
class P {
  x = 1;
  m(): number {
    return this.x + 2;
  }
}
class Box<T extends object> {
  v: T;
  constructor(v: T) {
    this.v = v;
  }
  copy(): T {
    const v = this.v;
    if (v instanceof P) return v;
    return Object.assign({}, v);
  }
}
function isP(v: unknown): v is P {
  return v instanceof P;
}
function made(): MyErr {
  return Object.assign(new Error("m"), { code: 7 });
}
function clone<T>(t: T): T {
  if (Array.isArray(t)) return t;
  if (typeof t === "object" && t !== null) return Object.assign({}, t);
  return t;
}
function values(): string {
  const pair: [number, string] = [1, "a"];
  const from = { n: 5 };
  const to = clone(from);
  from.n = 6;
  return [
    String(clone([1, 2]).length),
    String(clone(pair)[0]),
    clone(pair)[1],
    clone("ab"),
    String(clone(() => 4)()),
    String(to.n),
  ].join("|");
}
function instances<T extends object>(t: T): T {
  if (isP(t)) return t;
  return Object.assign({}, t);
}
function failures<T extends object>(t: T): T {
  return t instanceof Error ? t : Object.assign({}, t);
}
// The test is in the function that calls the one that copies.
function copied<T extends object>(t: T): T {
  return Object.assign({}, t);
}
function outer<U extends object>(u: U): U {
  if (Array.isArray(u)) return u;
  return copied(u);
}
function all<T extends object>(ts: T[]): T[] {
  return ts.map((t) => (t instanceof P ? t : Object.assign({}, t)));
}
// The repair: the properties by name, or onto a value that has them.
function named(e: MyErr): string {
  const byName = Object.assign({}, e, { name: e.name, message: e.message });
  const onto = Object.assign(new Error("n"), { code: e.code + 2 });
  return `${onto.code}|${byName.message}|${onto.message}`;
}
function main(): string {
  const e = failures(made());
  return [
    values(),
    String(instances(new P()).m()),
    `${e.code}|${failures({ a: 7 }).a}`,
    `${e.message}|${failures(made()).message}`,
    String(outer([1, 2]).length),
    `${outer({ a: 1 }).a}:${outer({ a: 2 }).a}:${instances({ a: 7 }).a}`,
    named(made()),
    String(all([new P()])[0]?.m()),
  ].join(" ") + `|${new Box(new P()).copy().m()} ${new Box({ b: "b" }).copy().b}!`;
}
