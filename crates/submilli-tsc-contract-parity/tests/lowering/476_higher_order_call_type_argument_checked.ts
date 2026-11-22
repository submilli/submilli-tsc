// throws: TypeError
// The instance's type arguments reach the higher-order call's own body
// (INT-051): `via(id, "n")(3)` runs `via<number, number>`, whose closure's
// `session.get<number>` of a stored string throws the `TypeError` its
// declaration documents.
import { get, set } from "submilli:session";
function id<T>(x: T): T {
  return x;
}
function via<A, B>(f: (a: A) => B, key: string): (a: A) => B {
  return (a) => get<B>(key) ?? f(a);
}
function main(): number {
  set("n", "text");
  return via(id, "n")(3);
}
