// throws: TypeError
// The type argument of a call of a generic function of a package reaches
// the callee (INT-036): `session.get<number>` of a stored string throws
// the `TypeError` its declaration documents.
import { get, set } from "submilli:session";
function main(): number {
  set("n", "text");
  const n = get<number>("n");
  return n ?? -1;
}
