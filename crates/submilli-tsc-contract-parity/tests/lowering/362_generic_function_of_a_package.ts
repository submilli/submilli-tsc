// result: 0
// A call of a generic function of a package (INT-036): `GenericCall` of
// its mangled name with the call's type arguments, written, from a type
// parameter in scope or inferred, its result cast from the erased slot.
// `session.get<T>` checks the stored value against `T`, which it reads
// from the call's type argument.
import * as session from "submilli:session";
import { get } from "submilli:session";
type Progress = { step: number; label: string };
function load<T>(key: string): T | undefined {
  return session.get<T>(key);
}
function main(): number {
  session.set("n", 3);
  const n = session.get<number>("n");
  if (n !== 3) { return 1; }
  session.set("p", { step: 2, label: "two" });
  const p = get<Progress>("p");
  if (p === undefined || p.step !== 2 || p.label !== "two") { return 2; }
  const missing = session.get<string>("absent");
  if (missing !== undefined) { return 3; }
  const any = session.get("n");
  if (any === undefined) { return 4; }
  if (load<number>("n") !== 3) { return 5; }
  const texts = load<string[]>("absent") ?? ["none"];
  if (texts.length !== 1) { return 6; }
  return 0;
}
