// result: 0
// A host function's type argument that is a generic interface at an instance
// of itself, whose nest ends (row `host-generics`, PRF-009). The pinned back
// end builds no descriptor for the inner instance where nothing else of the
// program holds it (SUB-2848, row `nested-host-type-argument`).
import * as session from "submilli:session";
interface Box<T> {
  v: T;
}
function main(): number {
  return session.get<Box<Box<number>>>("k") === undefined ? 0 : 1;
}
