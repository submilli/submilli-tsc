// result: 0
// A `JSON.stringify` that gives no text (JavaScript's `undefined`, at the type
// `string` TypeScript gives the call) is `undefined` where a test, a `??`, a
// `?.`, or a result, an argument or a literal's member whose type names
// `undefined` takes it, as a read that finds no value is (I-885; row
// `json-stringify-result`, the operator's O-126).
type Texts = { s?: string; t: string | undefined };
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
const nothing = (): void => {};
function held(v: unknown): string {
  const s = JSON.stringify(v);
  if (s === undefined) {
    return "u";
  }
  return s;
}
function generic<T>(v: T): string {
  return JSON.stringify(v) ?? "none";
}
function chained(v: (() => void) | number): number | undefined {
  return JSON.stringify(v)?.length;
}
function placed(v: unknown): string | undefined {
  return JSON.stringify(v);
}
function fields(v: unknown): string {
  const texts: Texts = { t: JSON.stringify(v), s: JSON.stringify(v) };
  return `${texts.s}|${texts.t}`;
}
function branched(v: unknown): string {
  return (typeof v === "string" ? v : JSON.stringify(v)) ?? "c";
}
function passed(t?: string): string {
  return t ?? "p";
}
function satisfied(v: unknown): string {
  const s = JSON.stringify(v) satisfies string;
  return ((JSON.stringify(v) as string) ?? "n") + (s ?? "n") + ((JSON.stringify(v) satisfies string) ?? "n");
}
function plain(v: { a: number }): string {
  return JSON.stringify(v) ?? "never";
}
function reached(v: unknown): string {
  try {
    return "x" + JSON.stringify(v).length;
  } catch (e) {
    return "threw";
  }
}
let text: string | undefined;
class Holder {
  t: string | undefined = undefined;
}
function stored(k: Holder, v: unknown): number {
  text = JSON.stringify(v);
  k.t = JSON.stringify(v);
  return text.length + k.t.length;
}
function tested(v: unknown, none: boolean, or: string, id: number): void {
  check(JSON.stringify(v) === undefined, none, id);
  check(!JSON.stringify(v), none, id + 1);
  check(JSON.stringify(v) || "or", or, id + 2);
  check(typeof JSON.stringify(v), none ? "undefined" : "string", id + 3);
  check(JSON.stringify(v, null, 2) ?? "or", or, id + 4);
  check(((JSON).stringify)(v) ?? "or", or, id + 5);
  check(JSON["stringify"](v) ?? "or", or, id + 6);
}
function main(): number {
  tested(undefined, true, "or", 10);
  tested(nothing, true, "or", 20);
  tested(nothing(), true, "or", 30);
  tested("a", false, '"a"', 40);
  tested(null, false, "null", 50);
  check(held(undefined), "u", 60);
  check(held([undefined]), "[null]", 61);
  check(held({ a: undefined }), "{}", 62);
  check(generic(undefined), "none", 63);
  check(generic(nothing), "none", 64);
  check(generic({ a: 1 }), '{"a":1}', 65);
  check(chained(nothing), undefined, 66);
  check(chained(12), 2, 67);
  check(placed(nothing), undefined, 68);
  check(fields(undefined), "undefined|undefined", 69);
  check(fields(1), "1|1", 70);
  check(branched(undefined), "c", 71);
  check(plain({ a: 1 }), '{"a":1}', 72);
  check(passed(JSON.stringify(nothing)) + passed(JSON.stringify(2)), "p2", 77);
  check(satisfied(undefined) + satisfied(1), "nnn111", 76);
  check(reached(undefined), "threw", 73);
  check(reached(12), "x2", 74);
  check(stored(new Holder(), "ab"), 8, 75);
  return failed;
}
