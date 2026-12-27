// result: 0
// A call's `?.` of a member passes the member's receiver as `this` (INT-054,
// CD-020 (b)): the chain holds the receiver (`#object_n`) before it reads
// the member (`#chain_n`), tests the member, and calls it with the held
// receiver. After another `?.` that tests (`x?.h.at?.(1)`), the rest of
// the chain from the call is held inside that `?.`'s rest, where the
// receiver is read. A built-in method an array holds at an object type
// runs on the array, as JavaScript runs it; where the member or a value
// before it is absent, nothing after it runs.
interface AtFn {
  (i: number): unknown;
}
type H = { at?: (i: number) => number | undefined; push(x: number): number };
type HS = { at?: AtFn; push(x: number): number };
type Outer = { at?: (i: number) => H | undefined; push(x: H): number };
let failed = 0;
let log = "";
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class S {
  static f: ((i: number) => number) | undefined = (i: number) => i * 2;
  static g(): number {
    return this.f?.(1) ?? 0;
  }
}
class C {
  v = 5;
  f?: (i: number) => number;
  m(): string {
    return String(this.f?.(1));
  }
}
const arr: H = [5, 6];
function get(): H {
  log = log + "g";
  return arr;
}
function holder(): { h: H } | undefined {
  log = log + "h";
  return { h: arr };
}
function arg(): number {
  log = log + "a";
  return 1;
}
function plain(x: H): string {
  return String(x.at?.(1));
}
function element(x: H): string {
  return String(x["at"]?.(0));
}
function signature(x: HS): string {
  return String(x.at?.(1));
}
function then(x: H): string {
  return String(x.at?.(1)?.toFixed(1));
}
function nested(x: { h: H } | undefined): string {
  return String(x?.h.at?.(1));
}
function nestedThen(x: { h: H } | undefined): string {
  return String(x?.h.at?.(1)?.toFixed(2));
}
function nestedElement(x: { h: H } | undefined): string {
  return String(x?.["h"]["at"]?.(1));
}
function twice(x: { o: Outer } | undefined): string {
  return String(x?.o.at?.(0)?.at?.(1)?.toFixed(1));
}
function satisfied(x: H): string {
  return String((x.at satisfies H["at"])?.(1));
}
function parenthesized(x: H): string {
  return String((x.at)?.(1));
}
function main(): number {
  const none: H = { push: (x: number) => x };
  check(plain(arr) + plain(none) === "6undefined", 1);
  check(element(arr) + element(none) === "5undefined", 2);
  const held: HS = [5, 6];
  check(signature(held) + signature({ push: (x: number) => x }) === "6undefined", 3);
  check(then(arr) + then(none) === "6.0undefined", 4);
  check(nested({ h: arr }) + nested(undefined) + nested({ h: none }) === "6undefinedundefined", 5);
  check(nestedThen({ h: arr }) + "|" + nestedThen(undefined) === "6.00|undefined", 6);
  check(nestedElement({ h: arr }) + nestedElement(undefined) === "6undefined", 7);
  check(parenthesized(arr) === "6", 8);
  // The receiver once, before the arguments; an absent member runs none.
  log = "";
  check(String(get().at?.(arg())) === "6" && log === "ga", 9);
  log = "";
  check(String(holder()?.h.at?.(arg())) === "6" && log === "ha", 10);
  log = "";
  check(String(none.at?.(arg())) === "undefined" && log === "", 11);
  // `this` of a class's optional field.
  const c = new C();
  const before = c.m();
  c.f = (i: number) => i * 3;
  check(before + c.m() === "undefined3", 12);
  // Two calls after a `?.`, each holding the receiver it passes.
  const outer: Outer = [arr];
  check(twice({ o: outer }) + "|" + twice(undefined) + "|" + twice({ o: { push: (x: H) => 0 } }) === "6.0|undefined|undefined", 13);
  // A class's `this` in its static member names the class; a member under
  // `satisfies` is the member, with its receiver.
  check(S.g() === 2, 14);
  check(satisfied(arr) + satisfied(none) === "6undefined", 15);
  return failed;
}
