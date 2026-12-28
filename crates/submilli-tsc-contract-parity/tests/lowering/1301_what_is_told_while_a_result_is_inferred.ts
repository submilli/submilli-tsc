// result: 0
// What an operand of a condition is, a value assigned before one and a key
// of a `case`'s write, in functions whose results are inferred (PRF-145,
// I-1735), and the truth of a type parameter bounded by its own view.
const KEYS = { first: "a", second: "b" } as const;
interface R {
  a: string | null;
  b: string | null;
  q: string | null;
}
function note(s: string): void {}
function tested(m: boolean | "x", x: string | number) {
  note("a");
  if (typeof m !== "boolean") return "";
  switch (true) {
    case m || typeof x === "string":
      break;
    default:
      return x.toFixed(1);
  }
  return "s";
}
function named(m: boolean | "x", x: string | number) {
  const isX = m === "x";
  if (isX) return "";
  switch (true) {
    case m || typeof x === "string":
      break;
    default:
      return x.toFixed(1);
  }
  return "s";
}
function flag(n: number): "a" | "" | null {
  return n > 1 ? "a" : n > 0 ? "" : null;
}
function within(n: number) {
  if (n < 0) return null;
  let y: "a" | "" | null = n > 0 ? within(n - 1) : null;
  if ((y &&= flag(n))?.toString()) {
    return y;
  }
  return n === 2 ? "a" : null;
}
class C {
  own(n: number) {
    if (n < 0) return null;
    let y: "a" | "" | null = this.own(n - 1);
    if ((y &&= flag(n))?.toString()) {
      return y;
    }
    return n === 2 ? "a" : null;
  }
}
function keyed(o: R, n: number) {
  if (!o.q) {
    return "";
  }
  while (n > 0) {
    const probe = o.q;
    const k = probe === "z" ? KEYS["first"] : KEYS["second"];
    switch (n) {
      case (o[k] = null, 1):
        break;
    }
    n -= o.q.length;
  }
  return o.q;
}
function falsy<T extends Readonly<T> & { a?: number }>(t: T): boolean {
  return !t;
}
function empty<T extends Readonly<T> & { readonly length: number }>(t: T): boolean {
  return !t;
}
function main(): number {
  if (tested(false, 2) + tested(true, 2) + tested("x", 1) !== "2.0s") return 1;
  if (named(false, 2) + named(true, 2) + named("x", 1) !== "2.0s") return 2;
  if (within(3) !== "a" || within(1) !== null) return 3;
  if (new C().own(3) !== "a" || new C().own(1) !== null) return 4;
  const o: R = { a: "", b: "", q: "x" };
  if (keyed(o, 1) !== "x" || o.b !== null || o.a !== "") return 5;
  if (!falsy<boolean>(false) || falsy(5) || falsy({ a: 1 })) return 6;
  if (!empty("") || empty("a") || empty([])) return 7;
  return 0;
}
