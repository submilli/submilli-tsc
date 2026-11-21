// throws: TypeError
// A value that holds a generic function inside its type is called at the
// call's type arguments (INT-049): `T = number` reaches `session.get<number>`,
// which throws on the stored string, as its declaration documents.
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
interface Box {
  f: <T>(key: string) => T | undefined;
}
type Loader = <T>(key: string) => T | undefined;
interface Methods {
  m<T>(key: string): T | undefined;
}
function make(): () => <T>(key: string) => T | undefined {
  return () => load;
}
function main(): number {
  set("s", "text");
  const maybe: Loader | undefined = load;
  const n = maybe === undefined ? -1 : maybe<number>("s");
  return n ?? -1;
}
