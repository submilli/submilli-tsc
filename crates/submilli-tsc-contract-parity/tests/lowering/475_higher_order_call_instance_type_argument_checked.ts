// throws: TypeError
// The instance's type argument reaches the generic argument's body
// (INT-051): `pipe(load)<number>` calls `load<number>`, whose
// `session.get<number>` of a stored string throws the `TypeError` its
// declaration documents.
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
function pipe<A, B>(f: (a: A) => B): (a: A) => B {
  return f;
}
function main(): number {
  set("n", "text");
  return pipe(load)<number>("n") ?? -1;
}
