// throws: TypeError
// The generic branch of a conditional callee is instantiated at the call's
// type arguments (INT-048): `T = number` reaches `session.get<number>`,
// which throws on the stored string, as its declaration documents.
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
function count(key: string): number {
  return key.length;
}
function main(): number {
  set("n", "text");
  const flag = Math.random() < 2;
  const n = (flag ? load : count)<number>("n");
  return n ?? -1;
}
