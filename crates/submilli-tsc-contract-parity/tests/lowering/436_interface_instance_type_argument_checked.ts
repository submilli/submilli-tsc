// throws: TypeError
// A generic value held at an interface of one call signature is the
// instance of that signature (INT-048): its call passes `T = number`.
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
interface NumLoader {
  (key: string): number | undefined;
}
function main(): number {
  set("n", "text");
  const i: NumLoader = load;
  return i("n") ?? -1;
}
