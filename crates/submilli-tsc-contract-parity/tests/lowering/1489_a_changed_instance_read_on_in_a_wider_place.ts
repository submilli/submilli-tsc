// result: undefined
// As `1488`, with an instance of another class of the same layout (PRF-411,
// D-1999; row `stale-class-read`): the read of `b.v` has JavaScript's value,
// and `p.a`, a later read, is `undefined` in JavaScript. The back end reads
// the field at its slot.
class C {
  a = "ca";
}
class D {
  d = "dd";
}
type Box = { v: string | D };
let change: () => void = () => {};
function isText(x: unknown): x is string {
  change();
  return typeof x === "string";
}
function shown(p: string | C): string {
  return typeof p === "string" ? p : String(p.a);
}
function main(): string {
  const b: Box = { v: "a" };
  change = () => {
    b.v = new D();
  };
  return isText(b.v) ? shown(b.v) : "no";
}
