// result: 0
// Values at the types TypeScript gives them (INT-127): an enum whose members
// are `NaN` (I-609), a generic value narrowed and taken apart (I-610), a
// `for…in`'s key over a generic object, captured and written (I-611), an
// optional method called through `super` (I-612), and an object type
// intersected with a generic mapped type, alone, spread and in a union
// (I-613).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum E { A = NaN, B = NaN }
function nan(e: E.A): string { return String(e); }

type Shape = { kind: "a"; a: string } | { kind: "b"; b: number };
function apart<T extends Shape>(t: T): string {
  if (t.kind === "a") {
    const { kind, ...rest } = t;
    return kind + JSON.stringify(rest);
  }
  return "b";
}

function keys<T extends object>(o: T, last: Extract<keyof T, string>): string {
  const seen: (() => string)[] = [];
  for (let k in o) {
    seen.push(() => k);
    if (k === last) {
      continue;
    }
    k = last;
  }
  return seen.map((f) => f()).join();
}
function values<T extends object>(o: T): string {
  let text = "";
  for (const k in o) {
    text += k.toUpperCase() + String(o[k]);
  }
  return text;
}

class Base {
  n = 3;
  present?(): number { return this.n; }
  absent?(): number;
  chained?(): { v: number } { return { v: this.n }; }
}
class Derived extends Base {
  all(): string {
    const present = super.present?.();
    return `${present} ${this.absent?.()} ${super.chained?.().v} ${super.present?.() ?? 0}`;
  }
}

type Named<T> = Readonly<T> & { name: string; size?: number };
type Either<T> = (Readonly<T> & { a: number; b: string }) | { a: string; b: number };
function reads<T extends { z: number }>(o: Named<T>): string {
  const { name, size = 7, ...rest } = o;
  const copy = { ...o, more: true };
  return [o.name, o["z"], size, "z" in rest, copy.name, copy.more, Object.keys(o).length].join();
}
function both<T extends { w?: number }>(o: Readonly<T> & Partial<T>, k: "w"): string {
  return [o.w, o["w"], o[k], k in o].join();
}
function element<T extends object>(o: Either<T> | undefined, k: "a" | "b"): string {
  if (o === undefined) {
    return String(o?.[k]);
  }
  const { [k]: held } = o;
  const read = o[k];
  return `${o[k]}${o?.[k]}${held}${typeof read === "string" ? read.length : read.toFixed(1)}`;
}
function listed<T extends object>(o: (Partial<T> & { 0: string }) | string[], k: 0): string {
  return o[k] + o[0];
}
class Held { v = 5; }
function instance<T extends { c: Held }>(o: Partial<T> & { x: Held }): number {
  return o.x.v + (o.c?.v ?? 0);
}

function main(): number {
  check(nan(E.B) === "NaN" && E.A !== E.B, 1);
  check(apart({ kind: "a", a: "x" }) === `a{"a":"x"}` && apart({ kind: "b", b: 1 }) === "b", 2);
  check(keys({ a: 1, b: 2, c: 3 }, "c") === "c,c,c", 3);
  check(values({ ab: 1, c: "x" }) === "AB1Cx", 4);
  check(new Derived().all() === "3 undefined 3 3", 5);
  check(reads<{ z: number }>({ name: "n", z: 1 }) === "n,1,7,true,n,true,2", 6);
  check(both<{ w?: number }>({ w: 4 }, "w") === "4,4,4,true", 7);
  check(element<{ z: number }>({ a: 1, b: "bb", z: 1 }, "b") === "bbbbbb2", 8);
  check(element<{ z: number }>({ a: "q", b: 6 }, "b") === "6666.0", 9);
  check(element<{ z: number }>(undefined, "a") === "undefined", 10);
  check(listed<{ z: number }>({ 0: "p" }, 0) === "pp" && listed<{ z: number }>(["w"], 0) === "ww", 11);
  check(instance<{ c: Held }>({ x: new Held(), c: new Held() }) === 10, 12);
  return failed;
}
