// result: 0
// A pattern's computed keys (INT-060): the key runs first (before an
// assignment target's reference, the read and its default); a key of one
// literal type names its property; another reads the element it names
// (by name of an object, a number by its string; by index of an array, a
// string by the number it names), a default where nothing is there; an
// object rest leaves a literal key's name out; and numeric names that are
// no array index read no element.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const log: string[] = [];
function key<K extends string>(k: K): K {
  log.push("k" + k);
  return k;
}
function literalKeys(): string {
  const o = { a: 1, b: "two", c: true };
  const k = "b";
  const r: Record<number, number> = { 1: 5 };
  const { [k]: b, [key("a")]: a, ["c"]: c } = o;
  const { [0 + 1]: one = 9 } = r;
  return `${a}${b}${c}${one}${log.join("")}`;
}
function dynamicKeys(r: Record<string, number>, k: string, n: number): string {
  const { [k]: a, [n]: b = 7, [k + "z"]: c = 8 } = r;
  return `${a}${b}${c}`;
}
function elements(xs: number[], i: number, t: `${number}`): string {
  const { [i]: a, [t]: b, [i + 5]: c = 6 } = xs;
  const { [i]: s } = "hé";
  return `${a}${b}${c}${s}`;
}
function decided<T extends Record<string, number>>(t: T, k: string, u: string | string[], i: number): string {
  const { [k]: b } = t;
  let c = 0;
  ({ [k]: c } = t);
  const { [i]: s } = u;
  return `${b}${c}${s}`;
}
function generic<T, K extends keyof T>(t: T, k: K): T[K] {
  const { [k]: v } = t;
  return v;
}
function bound<T extends number[]>(t: T, i: number): number {
  const { [i]: v } = t;
  let w = 0;
  ({ [i]: w } = t);
  return v + w;
}
function literalUnion(l: "a" | "b"): number {
  const { [l]: w = 0 } = { a: 1, b: 2 };
  return w;
}
function rests(): string {
  const k = "a";
  const { [k]: a, ...rest } = { a: 1, b: 2, c: 3 };
  return `${a}${JSON.stringify(rest)}`;
}
function assigned(src: Record<string, number>): string {
  log.length = 0;
  const o = { p: 0 };
  const target = (): { p: number } => {
    log.push("t");
    return o;
  };
  let a = 0;
  let missing = 0;
  ({ [key("x")]: target().p, [key("y")]: a = 1, [key("w")]: missing = 4 } = src);
  return `${o.p}${a}${missing}${log.join("")}`;
}
function numericNames(xs: number[], t: [number, number]): string {
  const { "-1": m = 5, "1.5": h = 6 } = xs;
  const { "-1": q = 8 } = t;
  let z = 0;
  ({ "-1": z = 3 } = xs);
  return `${m}${h}${q}${z}`;
}
function main(): number {
  check(literalKeys() === "1twotrue5ka", 1);
  check(dynamicKeys({ a: 1, "2": 2 }, "a", 2) === "128", 2);
  check(dynamicKeys({ a: 1, az: 3 }, "a", 5) === "173", 3);
  check(elements([1, 2], 0, "1") === "126h", 4);
  check(elements([1, 2, 3, 4, 5, 6, 7], 1, "0") === "217é", 5);
  check(rests() === '1{"b":2,"c":3}', 6);
  check(decided({ a: 4 }, "a", "xyz", 1) === "44y", 9);
  check(decided({ a: 4 }, "a", ["p", "q"], 0) === "44p", 10);
  check(assigned({ x: 9, y: 2 }) === "924kxtkykw", 7);
  check(numericNames([1], [1, 2]) === "5683", 8);
  check(generic({ a: 3, b: "s" }, "a") === 3, 11);
  check(bound([4, 5], 1) === 10, 12);
  check(literalUnion("b") === 2, 13);
  return failed;
}
