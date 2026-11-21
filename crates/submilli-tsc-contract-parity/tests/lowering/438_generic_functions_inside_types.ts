// result: 0
// Generic function types inside other types (INT-049): a member's, an
// alias's body, an element's, a union member's with `undefined`, a
// function type's parameter's and result's, a type argument's, an
// interface's generic method and an optional generic property; each value
// that holds one is called at the call's own type arguments, which reach
// the body (the session's `get<T>` tests what it reads at `T`). An object
// literal whose generic property is converted at its contextual type is
// of the type its converted properties make (I-233).
import { get, set } from "submilli:session";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
interface Box {
  f: <T>(key: string) => T | undefined;
  g?: <T>(key: string) => T | undefined;
}
type Loader = <T>(key: string) => T | undefined;
interface Methods {
  m<T>(key: string): T | undefined;
}
function use(take: (h: <T>(key: string) => T | undefined) => number): number {
  return take(load);
}
function make(): () => <T>(key: string) => T | undefined {
  return () => load;
}
function first<A>(xs: A[]): A {
  return xs[0];
}
function main(): number {
  set("n", 5);
  set("s", "text");
  const box: Box = { f: load, g: load };
  check(box.f<number>("n") === 5, 1);
  check(box.f<string>("s") === "text", 2);
  check(box.g === undefined ? false : box.g<number>("n") === 5, 3);
  const loaders: Loader[] = [load];
  check(loaders[0]<string>("s") === "text", 4);
  const maybe: Loader | undefined = failed === 0 ? load : undefined;
  check(maybe === undefined ? false : maybe<number>("n") === 5, 5);
  check(use((h) => h<number>("n") ?? -1) === 5, 6);
  check(make()()<string>("s") === "text", 7);
  check(first([load])<number>("n") === 5, 8);
  const methods: Methods = { m: load };
  check(methods.m<number>("n") === 5, 9);
  const converted: { f: (key: string) => number | undefined } = { f: load };
  check(converted.f("n") === 5, 10);
  // A union narrowed by a member's name: the interface's runtime test
  // holds its generic method (D-240).
  const either: Methods | { k: number } = failed === 0 ? methods : { k: 1 };
  check("m" in either ? either.m<number>("n") === 5 : false, 11);
  // A generic closure of a structural bound.
  const pick = <F extends "a" | "bc">(f: F): number => f.length;
  check(pick("bc") === 2, 12);
  return failed;
}
