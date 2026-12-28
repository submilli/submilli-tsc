// result: 1|1:2|0|3|4:5:6|5:4|2|1,9|7:q|x,y|1:none|8:2|true|2:b|0,1|none:x|z:1:q
// `Object.assign` at the type of its value (rows
// `object-assign-primitive-source`, O-215, `object-assign-nullish-source`,
// O-216, and `object-assign-instance-source`, O-217; PRF-061, D-1168): a
// source that is a primitive, `undefined` or `null` adds nothing, and one
// that is an instance, an array or a function its own properties. Each was
// a refusal, or typed as the source.
class P {
  x = 1;
  m(): number {
    return this.x;
  }
}
class R {
  y = 2;
}
interface Options {
  b: number;
}
function flagged(flag: boolean): string {
  const r = Object.assign({ a: 1 }, flag && { b: 2 });
  return "b" in r ? String(r.a) + ":" + String(r.b) : String(r.a);
}
function optional(o?: Options): string {
  const r = { a: 1, ...o };
  return String(Object.assign({ a: 1 }, o).a) + ":" + (r.b === undefined ? "none" : "some");
}
type Shape = { k: "n"; n: number } | { k: "s"; s: string };
function kept(flag: boolean): string {
  const r = Object.assign({ last: null as string | null }, flag && { last: "x" });
  return r.last ?? "none";
}
function shaped(shape?: Shape): string {
  const r = Object.assign({ z: "z" }, shape);
  if ("k" in r) {
    return r.k === "n" ? String(r.n) : r.s;
  }
  return r.z;
}
function generic<T extends { a: number }>(t: T): T & { b: number } {
  return Object.assign(t, { b: 2 });
}
function main(): string {
  const none: null = null;
  const both = Object.assign(new P(), new R(), { x: 4 });
  const xs = Object.assign([3, 4], [5]);
  const held = Object.assign({}, new P());
  const named = Object.assign({}, { n: 7 }, none, { s: "q" });
  const target = { a: 1 };
  const g = generic({ a: 8 });
  return [
    flagged(false),
    flagged(true),
    String(Object.keys(Object.assign({}, new Error("m"))).length),
    String(Object.keys(Object.assign({}, "abc")).length),
    [both.x, both.y + 3, both.m() + 2].join(":"),
    xs.join(":"),
    String(Object.assign({}, [1, 2])[1]),
    [held.x, Object.assign({}, { x: 9 }, 5, true).x].join(),
    String(named.n) + ":" + named.s,
    Object.keys(Object.assign({}, new P(), new R())).join(),
    optional(),
    String(g.a) + ":" + String(g.b),
    String(Object.assign(target, { a: 2 }) === target),
    String(target.a) + ":b",
    Object.keys(Object.assign({}, ["p", "q"])).join(),
    kept(false) + ":" + kept(true),
    [shaped(), shaped({ k: "n", n: 1 }), shaped({ k: "s", s: "q" })].join(":"),
  ].join("|");
}
