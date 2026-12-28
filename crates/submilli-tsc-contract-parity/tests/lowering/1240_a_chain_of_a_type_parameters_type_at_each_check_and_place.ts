// result: 0
// A `?.` of a read that may find no value whose chain is of a type parameter's
// type (row `missing-value`, INT-143, I-684): at each check, and in each place
// whose type names `undefined`, the chain is `undefined` where the read finds
// none, as JavaScript's is, and what it reads where it finds one, a present
// `undefined` of an instance `number | undefined` too. Of an unconstrained and
// a constrained parameter; a chain that ends in a field, an element, an element
// by a type parameter's key, a call and a method's call; through a tested step,
// a local, a `Record`, a class's field.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
type V<T> = { v: T };
type N = number | undefined;
function absent<T>(x?: T): boolean {
  return x === undefined;
}
// Each check and place of a chain, as a text of its results.
function checks<T>(vs: V<T>[], i: number, d: T): string {
  const out: string[] = [];
  const say = (x: boolean): void => {
    out.push(x ? "1" : "0");
  };
  say(vs[i]?.v === undefined);
  say(undefined !== vs[i]?.v);
  say((vs[i]?.v ?? d) === d);
  say((vs[i]?.v || d) === d);
  say(!vs[i]?.v);
  say(typeof vs[i]?.v === "undefined");
  say(vs[i]?.v ? true : false);
  if (vs[i]?.v) {
    say(true);
  } else {
    say(false);
  }
  switch (vs[i]?.v) {
    case undefined:
      say(true);
      break;
    default:
      say(false);
  }
  say((vs[i]?.v as unknown) === undefined);
  say(absent<T>(vs[i]?.v));
  const o: { q?: T } = { q: vs[i]?.v };
  say(o.q === undefined);
  const list: (T | undefined)[] = [vs[i]?.v];
  say(list[0] === undefined);
  const typed: T | undefined = vs[i]?.v;
  say(typed === undefined);
  const held = vs[i]?.v;
  say(held === undefined);
  say((held ?? d) === d);
  let later: T | undefined = d;
  later = vs[i]?.v;
  say(later === undefined);
  o.q = d;
  o.q ??= vs[i]?.v;
  say(o.q === undefined);
  vs[i]?.v;
  return out.join("");
}
function constrained<T extends number>(vs: V<T>[], i: number, d: T): string {
  const held = vs[i]?.v;
  const n: number | undefined = vs[i]?.v;
  return [vs[i]?.v === undefined, (vs[i]?.v ?? d) === d, !vs[i]?.v, held === undefined, n === undefined, vs[i]?.v === 1].join();
}
function field<T>(vs: V<T>[], i: number): T | undefined {
  return vs[i]?.v;
}
function element<T>(vs: T[][], i: number, j: number): T | undefined {
  return vs[i]?.[j];
}
function byKey<T extends object, K extends keyof T>(vs: T[], i: number, k: K): T[K] | undefined {
  return vs[i]?.[k];
}
function called<T>(vs: (() => T)[], i: number): T | undefined {
  return vs[i]?.();
}
function method<T>(vs: { g(): T }[], i: number): T | undefined {
  return vs[i]?.g();
}
function inner<T>(vs: { w: V<T>[] }[], i: number, j: number): T | undefined {
  return vs[i]?.w[j]?.v;
}
function local<T>(vs: V<T>[], i: number): T | undefined {
  const at = vs[i];
  return at?.v;
}
function keyed<T>(r: Record<string, V<T>>, k: string): T | undefined {
  return r[k]?.v;
}
function either<T>(vs: V<T | string>[], i: number): T | string | undefined {
  return vs[i]?.v;
}
class Shelf<T> {
  private items: V<T>[];
  constructor(items: V<T>[]) {
    this.items = items;
  }
  at(i: number): T | undefined {
    return this.items[i]?.v;
  }
  or(i: number, d: T): T {
    return this.items[i]?.v ?? d;
  }
}
interface P {
  a: number;
  b?: string;
}
// The chain at the member's own type: the key's optional member may be absent.
function member<K extends keyof P>(vs: P[], i: number, k: K): P[K] {
  return vs[i]?.[k];
}
function memberText<K extends keyof P>(vs: P[], i: number, k: K): string {
  return String(vs[i]?.[k]);
}
// The chain at `T` where it finds a value, a present `undefined` too.
function atT<T>(vs: V<T>[], i: number): T {
  return vs[i]?.v;
}
function main(): number {
  const vs: V<N>[] = [{ v: 1 }, { v: undefined }];
  check(checks<N>(vs, 0, 7) === "010000110000000000", "present " + checks<N>(vs, 0, 7));
  check(checks<N>(vs, 1, 7) === checks<N>(vs, 5, 7), "present `undefined` " + checks<N>(vs, 1, 7));
  check(checks<N>(vs, 5, 7) === "101111001111111110", "missing " + checks<N>(vs, 5, 7));
  check(checks<number>([{ v: 1 }], 5, 7) === "101111001111111110", "missing, of `number`");
  check(constrained([{ v: 1 }], 0, 7) === "false,false,false,false,false,true", "constrained, present");
  check(constrained([{ v: 1 }], 5, 7) === "true,true,true,true,true,false", "constrained, missing");
  check(field<N>(vs, 0) === 1 && field<N>(vs, 1) === undefined && field<N>(vs, 5) === undefined, "a field");
  const rows: N[][] = [[1, undefined]];
  check(element<N>(rows, 0, 0) === 1 && element<N>(rows, 0, 1) === undefined, "an element");
  check(element<N>(rows, 0, 5) === undefined && element<N>(rows, 5, 0) === undefined, "an element, missing");
  const ps: P[] = [{ a: 1 }];
  check(byKey(ps, 0, "a") === 1 && byKey(ps, 0, "b") === undefined && byKey(ps, 5, "a") === undefined, "a key");
  check(called<N>([() => 2], 0) === 2 && called<N>([() => undefined], 0) === undefined, "a call");
  check(called<N>([() => 2], 5) === undefined, "a call, missing");
  check(method<N>([{ g: () => 2 }], 0) === 2 && method<N>([{ g: () => 2 }], 5) === undefined, "a method");
  const nested: { w: V<N>[] }[] = [{ w: vs }];
  check(inner<N>(nested, 0, 0) === 1 && inner<N>(nested, 0, 5) === undefined && inner<N>(nested, 5, 0) === undefined, "an inner step");
  check(local<N>(vs, 0) === 1 && local<N>(vs, 5) === undefined, "a held base");
  check(keyed<N>({ a: { v: 3 } }, "a") === 3 && keyed<N>({}, "a") === undefined, "a `Record`");
  check(either<number>([{ v: "s" }], 0) === "s" && either<number>([], 0) === undefined, "a union with the parameter");
  const shelf = new Shelf<number>([{ v: 4 }]);
  check(shelf.at(0) === 4 && shelf.at(5) === undefined && shelf.or(5, 6) === 6, "a class's parameter");
  check(member(ps, 0, "a") === 1 && member(ps, 0, "b") === undefined, "an optional member's key");
  check(memberText(ps, 0, "a") === "1" && memberText(ps, 0, "b") === "undefined", "an optional member's key, as a text");
  check(atT<N>(vs, 0) === 1 && atT<N>(vs, 1) === undefined, "at `T`, present");
  return failures;
}
