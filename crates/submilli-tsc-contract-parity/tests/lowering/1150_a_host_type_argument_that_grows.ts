// result: 0
// A host function's type argument that is a generic interface whose member
// is of another instance of it at every level (row `host-generics`, PRF-009):
// its run-time test follows the references, as a cast's does. The
// back end builds its descriptor since `submilli-engine` 0.6.8 (SUB-2270, row
// `generic-bound-descriptor`).
import * as session from "submilli:session";
interface Nested<T> {
  value: T;
  next?: Nested<T[]>;
}
function main(): number {
  session.set("nested", { value: "a", next: { value: ["b"] } });
  const nested = session.get<Nested<string>>("nested");
  return nested !== undefined && nested.next?.value.length === 1 ? 0 : 1;
}
