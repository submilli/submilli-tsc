// result: stringaanewqyz4|a44undefinedqy|abb|aqyaaa|aaaaa4|1qyz2qyzobject3qyzqyz4|aaa|6trueobject6
// The ways that an `Object.assign`'s value with a `Record` goes to readers that
// do not read it by TypeScript's signature, each beside a key's read that is
// written back, and reads by a key of a member that is `this` (PRF-273).
type Rec = Record<string, number>;
type Wide = { readonly [k: string]: string | number };
const marks: Rec = { q: 4, y: 6 };
const yes = (): boolean => true;
const no = (): boolean => false;
const made = () => Object.assign({ z: "a" as string | number }, marks);
const list = (v: Rec): string => Object.keys(v).sort().join("");
function id<T>(v: T): T {
  return v;
}
function wrap<T>(v: T) {
  return { v };
}
function via<T, U>(v: T, g: (t: T) => U): U {
  return g(v);
}
function generics(j: string, k: string): string {
  const r = made();
  r[j] = r[k];
  const c = id(r);
  c["new" as string] = c[k];
  return `${typeof c[j]}${c[j]}${c.z}${list(wrap(r).v)}${via(r, (t) => Object.keys(t).length)}`;
}
function choices(j: string, k: string): string {
  const r = made();
  r[j] = r[k];
  const c = yes() ? r : { ...r };
  c[k] = c["q" as string];
  const d = no() ? r : undefined;
  return `${c[j]}${c[k]}${r[k]}${typeof d}${list(yes() ? marks : r)}`;
}
function lets(j: string, k: string): string {
  let r = Object.assign({ z: "a" as string | number }, marks);
  r[j] = r[k];
  let last = r;
  r = Object.assign({ z: "b" as string | number }, marks);
  r[j] = r[k];
  const before = last[j];
  last = r;
  let z: string | number = 1;
  ({ z } = last);
  return `${before}${last[j]}${z}`;
}
function patterns(j: string, k: string): string {
  const r = made();
  r[j] = r[k];
  const { z, ...rest } = r;
  const { v: { z: inner }, v } = { v: r };
  const show = ({ z: given }: { z: string | number }): string => `${given}`;
  return `${z}${list(rest)}${inner}${v[j]}${show(r)}`;
}
function members(j: string, k: string): string {
  const r = made();
  r[j] = r[k];
  const o = { p: r, n: 1 };
  const nest = { q: { ...o } };
  const g = () => ({ r });
  const wide: Wide = r;
  return `${o.p[j]}${o.p.z}${nest.q.p[k]}${g().r.z}${wide[j]}${wide.q}`;
}
class Shower {
  #count = 0;
  show(v: Rec): string {
    this.#count += 1;
    return `${this.#count}${list(v)}`;
  }
  twice(v: Rec): string {
    return this.show(v) + this.show(v);
  }
  back<T>(v: T): T {
    return v;
  }
}
const tool = { log: (v: Rec): string => typeof v, size(v: Rec): number { return Object.keys(v).length; } };
function called(j: string, k: string): string {
  const r = made();
  r[j] = r[k];
  const run = (h: (v: Rec) => string): string => h(r);
  const back = new Shower().back(r);
  back[k] = back["q" as string];
  return `${new Shower().twice(r)}${tool.log(r)}${tool.size(r)}${run((v) => list(v))}${run(list)}${back[k]}`;
}
function tested(j: string, k: string): string {
  const r = made();
  r[j] = r[k];
  if (j > "a") {
    r["low" as string] = r[j];
  }
  if (j === "none") {
    return "none";
  }
  switch (k) {
    case "none":
      return "none";
    default:
      return `${r[j]}${r[k]}${r["low" as string]}`;
  }
}
// A read of `this`, and one that a callback gives back.
class Node1 {
  n = 7;
  read(k: string) {
    const r = Object.assign({ z: this, y: 1 }, marks);
    return r[k];
  }
  get go() {
    return no() ? 1 : this.read("z");
  }
}
class Node2 extends Node1 {
  get went() {
    return no() ? 1 : this.read("y");
  }
}
const inner = { f: () => mapped("y"), n: 2 };
function mapped(k: string) {
  const r = Object.assign({ z: inner, y: 1 }, marks);
  return [r[k]].map((e) => e)[0];
}
function circles(): string {
  const at = new Node2();
  const went: unknown = at.went;
  const go: unknown = at.go;
  return `${went}${go === at}${typeof mapped("z")}${inner.f()}`;
}
function main(): string {
  return [generics, choices, lets, patterns, members, called, tested]
    .map((f) => f("y", "z"))
    .concat(circles())
    .join("|");
}
