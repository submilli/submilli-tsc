// throws: TypeError
// An assignment of a generic value whose value is read writes the
// instance at the target's type (INT-048): a call through the target
// passes `T = number`, which `session.get<number>` tests against the
// stored string.
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
function main(): number {
  set("n", "text");
  let held: (key: string) => number | undefined = (key) => -1;
  const g = (held = load);
  return held("n") ?? -1;
}
