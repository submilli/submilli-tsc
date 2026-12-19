// result: 3|6|0,4,5,9|7x|3|1|x|y|4|false|false|x+y+false|number,string,string,boolean|true|3|1xyfalse|b,1,2,1,2|5|7|012|001324|true|4|4|4|q|2|2|2|3|0|a|1|2|mn|m|n|w|1|m#k|1|5
// Values of a variadic tuple's type (`[number, ...U]`, `[...U, number]`,
// `[number, ...U, boolean]`; CD-032, INT-091; I-393's `[...U]`): built
// by an array literal with a spread, read by index past the fixed prefix,
// `length`, `at`, `slice`, `map`, `includes`, written and pushed, iterated
// (`for…of`, `for…in`, `forEach`), passed to a generic and a wider slot,
// cast, held in a generic class's field, and taken apart by an array
// pattern. (The bounds are readonly arrays: a tuple at a mutable array
// bound is row `array-invariance`'s error, O-20, PRF-020.)
function i393<U extends readonly number[]>(u: U): number { const t: [...U] = [...u]; return t.length + t[0]; }
function k<U extends readonly number[]>(u: U): number { const t: [...U] = [...u]; let s = 0; for (const x of t) s += x; return s; }
function sp<U extends readonly number[]>(u: U): number[] { const t: [0, ...U] = [0, ...u]; return [...t, 9]; }
function i0<U extends readonly string[]>(u: U): string { const t: [number, ...U] = [7, ...u]; const a = t[0]; const b = t[1]; return String(a) + String(b); }
function last<U extends readonly string[]>(u: U): number { const t: [...U, number] = [...u, 3]; return t[t.length - 1] as number; }
function r<U extends readonly string[]>(u: U): string {
  const t: [number, ...U, boolean] = [1, ...u, false];
  const i = 2;
  return [t[0], t[1], t[i], t.length, t[t.length - 1], t.at(-1), t.slice(1).join("+"), t.map((x) => typeof x).join(","), t.includes("y"), t.indexOf(false), t.join("")].join("|");
}
function w<U extends readonly number[]>(u: U): string {
  const t: [string, ...U] = ["a", ...u];
  t[0] = "b";
  t.push(...u);
  const n = t.length;
  return t.join(",") + "|" + n;
}
function it<U extends readonly number[]>(u: U): string {
  const t: [0, ...U] = [0, ...u];
  let s = 0;
  for (const x of t) s += x;
  let keys = "";
  for (const key in t) keys += key;
  let e = "";
  t.forEach((x, i) => { e += String(i) + String(x); });
  return [s, keys, e, Array.isArray(t)].join("|");
}
function id<T>(x: T): T { return x; }
function len<T extends readonly unknown[]>(x: T): number { return x.length; }
function flow<U extends readonly number[]>(u: U): string {
  const t: [string, ...U] = ["q", ...u];
  const t2 = id(t);
  const t3: readonly unknown[] = t;
  const t4: readonly unknown[] = t2;
  return [len(t), t2.length, t3.length, t4[0]].join("|");
}
function casts<U extends readonly number[]>(u: U, x: unknown): string {
  const t = [1, ...u] as [number, ...U];
  const back = t as unknown as number[];
  // (`x as [string, ...U]` is refused: the back end admits the middle of
  // a type variable untested, row `cast-erased`.)
  return [t.length, back.length, (x as unknown[]).length].join("|");
}
class Box<U extends readonly unknown[]> {
  t: [number, ...U];
  constructor(u: U) { this.t = [0, ...u]; }
  size(): number { return this.t.length; }
  first(): number { return this.t[0]; }
}
function patterns<U extends readonly string[]>(u: U): string {
  const t: [number, ...U] = [1, ...u];
  const [a, ...rest] = t;
  const [, second] = t;
  const [, , third = "z", fourth = "w"] = t;
  let x = 0;
  let y: unknown;
  [x, y] = t;
  return [a, rest.length, rest.join(""), second, third, fourth, x, y].join("|");
}
function suffix<U extends readonly string[]>(u: U): string {
  const t: [...U, number] = [...u, 5];
  const [h, ...tl] = t;
  return [h, tl.length, tl.join("")].join("|");
}
function main(): string {
  const b = new Box<[string, string]>(["a", "b"]);
  return [
    i393([1, 2]), k([1, 2, 3]), sp([4, 5]).join(","), i0(["x"]), last(["p", "q"]),
    r<["x", "y"]>(["x", "y"]), w<[1, 2]>([1, 2]), it<[3, 4]>([3, 4]), flow<[1, 2, 3]>([1, 2, 3]),
    casts<[2]>([2], ["s", 2]), [b.size(), b.first(), b.t[1]].join("|"),
    patterns<["m", "n"]>(["m", "n"]) + "#" + suffix<["k"]>(["k"]),
  ].join("|");
}
