// result: 0
// INT-049, review round 1: a generic value at a generic type of its own
// positions is passed as it is (a tuple result, a curried generic
// result, bounds that differ by an alias label, a union of two such
// types), and an array or a tuple literal of converted elements is of
// their types; the session's `get<T>` observes the type arguments that
// reach a body.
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
function pair<T>(x: T): [T, T] {
  return [x, x];
}
type L = <T>(key: string) => T | undefined;
type L2 = <T>(key: string) => T | undefined;
type P = (key: string) => number | undefined;
type AB = "a" | "bc";
type G1 = <T extends AB>(k: T) => T;
function idS<T extends "a" | "bc">(k: T): T {
  return k;
}
function main(): number {
  set("n", 5);
  set("s", "text");
  const g: <U>(x: U) => [U, U] = pair;
  check(g(3)[1] === 3, 1);
  const k: <A>(a: A) => <B>(b: B) => A = <A,>(a: A) => <B,>(b: B): A => a;
  check(k(3)("x") === 3, 2);
  const s: G1 = idS;
  check(s("bc").length === 2, 3);
  const u: L | L2 = load;
  check(u !== undefined, 4);
  const xs: P[] = [load, load];
  check(xs[1]("n") === 5, 5);
  const t: [P, number] = [load, 1];
  check(t[0]("n") === 5, 6);
  return failed;
}
