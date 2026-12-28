// result: 0
// An intersection with a generic mapped type (D-1181, I-613) where a cast
// tests it, where a literal of spreads alone makes it, where it holds itself
// or is too large to write out, and beside a class's instance: each check
// prints its number where it fails. A declaration's members and bases are
// tested as the cast's own type is (D-1182). (A cast is checked, O-40:
// JavaScript throws in none of checks 1 to 5, 7 and 16 to 25.)

let failed = 0;
function check(holds: boolean, id: number): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}
function throws(run: () => void): boolean {
  try {
    run();
    return false;
  } catch (e) {
    return e instanceof TypeError;
  }
}

type W<T> = Partial<T> & { x: number };
interface Box<T> { w: W<T>; ws?: W<T>[] }
function cast<T extends object>(u: unknown): number { return (u as W<T>).x; }
function listed<T extends object>(u: unknown): number { return (u as W<T>[])[0]!.x; }
function boxed<T extends object>(u: unknown): number { return (u as Box<T>).w.x; }
function parsed<T extends object>(text: string): number {
  const v: W<T> = JSON.parse(text);
  return v.x;
}
function keyed<K extends string>(u: unknown): number {
  const v = u as Record<K, number> & { x: string };
  return v.x.length;
}

class Slot<U> { constructor(public v: U) {} }
class Slots<U> { constructor(public s: Slot<U>, public m: U[]) {} }
interface Held1<U> { v: U }
interface Held2<T> extends Held1<W<T>> { z: number }
type S<T> = { [K in keyof T]: string } & { x: number };
interface Texts<T extends { a: number }> { p: S<T>; q?: S<T>[] }
function slot<T extends object>(u: unknown): number { return (u as Slot<W<T>>).v.x; }
function slots<T extends object>(u: unknown): number { return (u as Slots<W<T>>).m[0]!.x; }
function nested<T extends object>(u: unknown): number { return (u as Held1<Held1<W<T>>>).v.v.x; }
function based<T extends object>(u: unknown): number { return (u as Held2<T>).v.x; }
function texts<T extends { a: number }>(u: unknown): number { return (u as Texts<T>).p.x; }
function parsedTexts<T extends { a: number }>(text: string): number {
  const v: Texts<T> = JSON.parse(text);
  return v.p.x;
}
// A class at such a type argument, tested by its callee's type parameter.
function to<X>(u: unknown): X { return u as X; }
class Cell<X> { constructor(public v: unknown) {} get(): X { return this.v as X; } }
class Items<U> extends Slot<U[]> { n = 1; }
function toSlot<T extends { a: number }>(u: unknown): number { return to<Slot<S<T>>>(u).v.x; }
function toOther<T extends { b: number }>(u: unknown): number { return to<Slot<S<T>>>(u).v.x; }
function toItems<T extends { a: number }>(u: unknown): number { return to<Items<S<T>>>(u).v[0]!.x; }
function inCell<T extends { a: number }>(u: unknown): number { return new Cell<Slot<S<T>>>(u).get().v.x; }

type Options<T> = Partial<T> & { retries: number; fallback?: Options<T> };
function merged<T>(a: Options<T>, b: Options<T>): Options<T> { return { ...a, ...b }; }
function beside<T>(a: Options<T>, b: { y: number }): number {
  const c = { ...a, ...b };
  const d = { ...b, ...a };
  return c.y + c.retries + d.y;
}

type L0<T> = Partial<T> & { x: number };
type L1<T> = Partial<T> & { x: number; a?: L0<T>; b?: L0<T> };
type L2<T> = Partial<T> & { x: number; a?: L1<T>; b?: L1<T> };
type L3<T> = Partial<T> & { x: number; a?: L2<T>; b?: L2<T> };
type L4<T> = Partial<T> & { x: number; a?: L3<T>; b?: L3<T> };
type L5<T> = Partial<T> & { x: number; a?: L4<T>; b?: L4<T> };
type L6<T> = Partial<T> & { x: number; a?: L5<T>; b?: L5<T> };
function same<U>(u: U): U { return u; }
function sizes<T>(o: L6<T>, p: L5<T>): number {
  const copy = { ...o, ...o };
  const either: L6<T> | L5<T> = copy.x === 1 ? o.a! : p;
  return same(o).a!.x + same(o.a!).x + [o].map((v) => v.a!)[0]!.x + either.x + [p, o.a!][1]!.x;
}

interface Node1<T> { child?: Omit<T, "id"> }
interface Node2<T> { child?: { up: Tree<T>; x: number } }
type Tree<T> = Node1<T> & Node2<T>;
function depth<T>(t: Tree<T>): number { return t.child ? 1 + depth<T>(t.child.up) : 0; }

class Held {
  constructor(public v: number = 3) {}
  m(): string { return "m"; }
}
function members<T extends { v: number; m(): string }>(o: Readonly<T> & Held, k: "v"): string {
  const { v } = o;
  return `${o.v}${o["v"]}${o[k]}${v}${o.m()}${o?.m()}${typeof o.m}`;
}
// (A copy of one beside a class's instance is refused, O-168.)
function copied<T extends object>(o: Readonly<T> & { v: number }): number {
  const c = { q: 1, ...o };
  return c.q + c.v;
}
function sized<T extends { size: number }>(o: Readonly<T> & Map<string, number>): number {
  return o.size;
}

class A {
  m?(): { f(): number } { return { f() { return 4; } }; }
  n?(): number { return 2; }
}
class B extends A {
  all(): string {
    return `${(super.m?.())?.f()} ${(super.n?.() as number | undefined)?.toFixed(1)}`;
  }
}

// Written to a target that is not its own type: by its known members, no
// value of it holds a generic function.
function targets<T extends object>(o: Partial<T> & { v: number }): string {
  let rest: { v: number };
  ({ ...rest } = o);
  let member: { v: number };
  ({ member } = { member: o });
  let element: { v: number };
  [element] = [o];
  const held: { at: { v: number } } = { at: { v: 0 } };
  ({ ...held.at } = o);
  let each: { v: number } = { v: 0 };
  let sum = 0;
  for (each of [o, o]) sum += each.v;
  return `${rest.v}${member.v}${element.v}${held.at.v}${sum}`;
}

function main(): number {
  check(cast<{ a?: 1 }>({ x: 1 }) === 1 && throws(() => cast<{ a?: 1 }>({ x: "s" })), 1);
  check(throws(() => cast<{ a?: 1 }>(null)) && throws(() => cast<{ a?: 1 }>([1])), 2);
  check(listed<{ a?: 1 }>([{ x: 2 }]) === 2 && throws(() => listed<{ a?: 1 }>([{}])), 3);
  check(boxed<{ a?: 1 }>({ w: { x: 3 } }) === 3 && throws(() => boxed<{ a?: 1 }>({ w: { x: "s" } })), 4);
  check(parsed<{ a?: 1 }>('{"x":4}') === 4 && throws(() => parsed<{ a?: 1 }>('{"x":"4"}')), 5);
  check(keyed<"a">({ a: 1, x: "xy" }) === 2, 6);
  check(throws(() => keyed<"a">({ a: 1, x: 2 })), 7);
  check(merged<{ url: string }>({ retries: 1, url: "a" }, { retries: 2 }).retries === 2, 8);
  check(beside<{ url: string }>({ retries: 1 }, { y: 3 }) === 7, 9);
  check(sizes<{}>({ x: 1, a: { x: 5 } }, { x: 2 }) === 25, 10);
  check(depth<{ id: number }>({ child: { up: { child: { up: {}, x: 1 } }, x: 1 } }) === 2, 11);
  check(members<Held>(new Held(), "v") === "3333mmfunction", 12);
  check(copied<{ v: number }>({ v: 4 }) === 5, 13);
  check(sized<{ size: number }>(new Map([["a", 1]])) === 1, 14);
  check(new B().all() === "4 2.0", 15);
  check(slot<{ a?: 1 }>(new Slot({ x: 1 })) === 1 && throws(() => slot<{ a?: 1 }>(new Slot({ x: "q" }))), 16);
  const one = new Slot({ x: 2 });
  const bad = new Slot({ x: "q" });
  check(slots<{ a?: 1 }>(new Slots(one, [{ x: 2 }])) === 2 && throws(() => slots<{ a?: 1 }>(new Slots(bad, [{ x: "q" }]))), 17);
  check(nested<{ a?: 1 }>({ v: { v: { x: 3 } } }) === 3 && throws(() => nested<{ a?: 1 }>({ v: { v: { x: "q" } } })), 18);
  check(based<{ a?: 1 }>({ v: { x: 4 }, z: 1 }) === 4 && throws(() => based<{ a?: 1 }>({ v: { x: "q" }, z: 1 })), 19);
  check(texts<{ a: number }>({ p: { x: 5, a: "s" } }) === 5 && throws(() => texts<{ a: number }>({ p: { x: 5, a: 5 } })), 20);
  check(parsedTexts<{ a: number }>('{"p":{"x":6,"a":"s"},"q":[{"x":1,"a":"t"}]}') === 6 && throws(() => parsedTexts<{ a: number }>('{"p":{"x":6,"a":"s"},"q":[{"x":1,"a":2}]}')), 21);
  const good = new Slot({ x: 7, a: "s" });
  const wrong = new Slot({ x: 7, a: 7 });
  check(toSlot<{ a: number }>(good) === 7 && throws(() => toSlot<{ a: number }>(wrong)), 22);
  check(toOther<{ b: number }>(new Slot({ x: 8, b: "s" })) === 8 && throws(() => toOther<{ b: number }>(new Slot({ x: 8 }))), 23);
  check(toItems<{ a: number }>(new Items([{ x: 9, a: "s" }])) === 9 && throws(() => toItems<{ a: number }>(new Items([{ x: 9, a: 9 }]))), 24);
  check(inCell<{ a: number }>(good) === 7 && throws(() => inCell<{ a: number }>(wrong)), 25);
  check(targets<{ a: number }>({ v: 4, a: 1 }) === "44448", 26);
  return failed;
}
