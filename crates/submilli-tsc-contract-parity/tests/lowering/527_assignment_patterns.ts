// result: 0
// Assignment patterns as statements (INT-059): a swap, object and array
// patterns, shorthand and renamed targets, defaults (run only where the
// read is `undefined`, after the reads before them), holes, nested
// patterns (with a default of their own), object and array rests, a
// tuple's rest, globals, a closure's captured name, names narrowed after
// the write, a target in parentheses, targets that are properties and
// elements (their receivers and keys evaluated before the read), and an
// array pattern of a string and of a `Set` (collected first), a string's
// with defaults and property targets (D-380).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let g1 = 1;
let g2: string | number = "s";
function swap(): string {
  let a = 1;
  let b = 2;
  [a, b] = [b, a];
  [g1, g2] = [g2 === "s" ? 5 : 6, g1];
  return `${a}${b}${g1}${g2}`;
}
function objects(): string {
  let a = 0;
  let x = "";
  let d = false;
  let e0 = 0;
  let e1 = 0;
  const o = { a: 1, b: "two", c: { d: true, e: [5, 6] } };
  ({ a, b: x, c: { d, e: [e0, e1] } } = o);
  return `${a}${x}${d}${e0}${e1}`;
}
function defaults(): string {
  let log = "";
  const mark = (s: string): string => {
    log += s;
    return s;
  };
  let x = "";
  let y = "";
  let z: string | null = "";
  const src: { x?: string; y?: string; z: string | null } = { y: "Y", z: null };
  ({ x = mark("x"), y = mark("y"), z = mark("z") } = src);
  let p = 0;
  let q = 0;
  let r = 0;
  [p, q = p * 3, r = q + 1] = [2];
  return `${x}${y}${z}|${log}|${p}${q}${r}`;
}
function arrays(): string {
  let a = 0;
  let b = 0;
  let c = 0;
  let all: number[] = [];
  const xs: number[] = [1, 2];
  [a, , c = 9] = xs;
  [, b] = xs;
  [...all] = xs;
  let n = 0;
  let more: [string, boolean] = ["", false];
  const t: [number, string, boolean] = [1, "s", true];
  [n, ...more] = t;
  return `${a}${b}${c}${all.length}${n}${more[0]}${more[1]}`;
}
function rests(): string {
  let a = 0;
  let others: { b: number; c: number } = { b: 0, c: 0 };
  ({ a, ...others } = { a: 1, b: 2, c: 3 });
  let head = 0;
  let tail: number[] = [];
  [head, ...tail] = [4, 5, 6];
  return `${a}${JSON.stringify(others)}${head}${tail.join("")}`;
}
function nestedDefaults(): string {
  let x = "";
  let y = "";
  const src: { n?: { m?: string } } = {};
  ({ n: { m: x = "dm" } = { m: "nm" } } = src);
  ({ n: { m: y = "dm" } = { m: "nm" } } = { n: { m: "zz" } });
  let u = 0;
  let w = 0;
  const none: [number, number][] = [];
  [[u, w] = [7, 8]] = none;
  return `${x}${y}${u}${w}`;
}
function members(): string {
  let log = "";
  const o = { x: 0, y: 0 };
  const arr = [1, 2];
  const get = (): { x: number; y: number } => {
    log += "g";
    arr[0] = 9;
    return o;
  };
  [get().x, o.y] = arr;
  const slots: number[] = [0, 0, 0];
  let i = 0;
  const next = (): number => {
    log += "i";
    return i++;
  };
  [slots[next()], slots[next()]] = [7, 8];
  const rec: Record<string, number> = {};
  const src: { a: number; b?: number } = { a: 3 };
  ({ a: rec["k"], b: rec.j = 4 } = src);
  return `${o.x}${o.y}${slots.join("")}${rec["k"]}${rec["j"]}|${log}`;
}
function captured(): number {
  let c = 0;
  const read = (): number => c;
  [c] = [42];
  return read();
}
function narrowed(): string {
  let v: string | number = "a";
  [v] = [5];
  const fixed = v.toFixed(1);
  let w: number | undefined;
  ({ w } = { w: 3 });
  return `${fixed}${w + 1}`;
}
function parenthesized(): string {
  let a = 0;
  const h = { v: 0 };
  [(a)] = [77];
  ({ v: (h.v) } = { v: 5 });
  return `${a}${h.v}`;
}
function iterables(): string {
  let c0 = "";
  let c1 = "";
  let cs: string[] = [];
  [c0, c1, ...cs] = "héllo";
  let s0 = 0;
  let s2 = 0;
  [s0, , s2] = new Set<number>([4, 5, 6]);
  return `${c0}${c1}${cs.length}${s0}${s2}`;
}
function strings(): string {
  const o = { p: "", q: "" };
  let a = "";
  [o.p, o.q, a = "z"] = "hé";
  const [b, c = "y"] = "h";
  return o.p + o.q + a + b + c;
}
function main(): number {
  check(swap() === "2151", 1);
  check(objects() === "1twotrue56", 2);
  check(defaults() === "xYnull|x|267", 3);
  check(arrays() === "12921strue", 4);
  check(rests() === '1{"b":2,"c":3}456', 5);
  check(nestedDefaults() === "nmzz78", 6);
  check(members() === "9278034|gii", 7);
  check(captured() === 42, 8);
  check(narrowed() === "5.04", 9);
  check(parenthesized() === "775", 10);
  check(iterables() === "hé346", 11);
  check(strings() === "hézhy", 12);
  return failed;
}
