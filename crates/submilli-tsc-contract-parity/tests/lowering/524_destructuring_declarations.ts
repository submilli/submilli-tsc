// result: 0
// Binding patterns in `let` and `const` (INT-057): object and array
// patterns, renamed and nested, holes, defaults (run only where the read
// is `undefined`, after the reads before them), object and array rests, a
// tuple's rest, an array read past its end with a default, `length` of a
// string and of an array, a union of objects read by name, a value held
// once, globals, `let` names written, a later name read by a closure, and
// a key an index signature reads with a default (`in` first).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const source: { top: number; rest: { inner?: string } } = { top: 1, rest: {} };
const { top, rest: { inner = "dflt" } } = source;
const [g0, , g2, ...gs] = [10, 11, 12, 13, 14];
function globals(): string {
  return `${top}${inner}${g0}${g2}${gs.length}${gs[1]}`;
}
function objects(): string {
  const o = { a: 1, b: "two", c: { d: true, e: [5, 6] } };
  const { a, b: renamed, c: { d, e: [e0, e1] } } = o;
  return `${a}${renamed}${d}${e0}${e1}`;
}
function defaults(): string {
  let log = "";
  const mark = (s: string): string => {
    log += s;
    return s;
  };
  const src: { x?: string; y?: string; z: string | null } = { y: "Y", z: null };
  const { x = mark("x"), y = mark("y"), z = mark("z") } = src;
  return `${x}${y}${z}|${log}`;
}
function defaultsReadEarlier(): number {
  const src: { p: number; q?: number; r?: number } = { p: 2 };
  const { p, q = p * 3, r = q + 1 } = src;
  return p + q + r;
}
function arrays(): string {
  const xs: number[] = [1, 2];
  const [a, b, c = 9, d = a + b]: number[] = xs;
  const [, second] = xs;
  const [...all] = xs;
  return `${a}${b}${c}${d}${second}${all.length}`;
}
function tuples(): string {
  const t: [number, string, boolean] = [1, "s", true];
  const [n, ...more] = t;
  const [, , flag] = t;
  return `${n}${more[0]}${more[1]}${more.length}${flag}`;
}
function objectRest(): string {
  const o = { a: 1, b: 2, c: 3 };
  const { a, ...others } = o;
  const { b: _b, ...withoutB } = o;
  return `${a}${JSON.stringify(others)}${JSON.stringify(withoutB)}`;
}
function lengths(): number {
  const { length } = "abcd";
  const { length: n } = [1, 2, 3];
  return length * 10 + n;
}
type Shape = { kind: "c"; size: number } | { kind: "s"; size: number; side: number };
function unions(): string {
  const shapes: Shape[] = [{ kind: "c", size: 1 }, { kind: "s", size: 2, side: 3 }];
  let out = "";
  for (const shape of shapes) {
    const { kind, size } = shape;
    out += kind + size;
  }
  return out;
}
function heldOnce(): string {
  let calls = 0;
  const make = (): { a: number; b: number } => {
    calls += 1;
    return { a: calls, b: calls };
  };
  const { a, b } = make();
  return `${a}${b}${calls}`;
}
function written(): number {
  let { a, b } = { a: 1, b: 2 };
  let [c, d] = [3, 4];
  a += b;
  c = c * d;
  return a + c;
}
function readAhead(): number {
  const g = (): number => a + b;
  const { a, b } = { a: 4, b: 5 };
  return g();
}
function records(): number {
  const r: Record<string, number> = { p: 1 };
  const { p, q = 5 } = r;
  return p * 10 + q;
}
function main(): number {
  check(globals() === "1dflt1012214", 1);
  check(objects() === "1twotrue56", 2);
  check(defaults() === "xYnull|x", 3);
  check(defaultsReadEarlier() === 2 + 6 + 7, 4);
  check(arrays() === "129322", 5);
  check(tuples() === "1strue2true", 6);
  check(objectRest() === `1{"b":2,"c":3}{"a":1,"c":3}`, 7);
  check(lengths() === 43, 8);
  check(unions() === "c1s2", 9);
  check(heldOnce() === "111", 10);
  check(written() === 15, 11);
  check(readAhead() === 9, 12);
  check(records() === 15, 13);
  return failed;
}
