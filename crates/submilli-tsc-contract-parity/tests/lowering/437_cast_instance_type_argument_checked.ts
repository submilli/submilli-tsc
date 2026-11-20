// throws: TypeError
// A cast of a generic value to a plain function type is its instance
// (INT-048): a call of it passes `T = number`.
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
function main(): number {
  set("n", "text");
  const c = load as (key: string) => number | undefined;
  return c("n") ?? -1;
}
