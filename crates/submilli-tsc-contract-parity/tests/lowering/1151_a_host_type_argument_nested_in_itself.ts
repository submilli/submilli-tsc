// result: 0
// A host function's type argument that is a generic interface at an instance
// of itself, whose nest ends (row `host-generics`, PRF-009). The back end
// builds the inner instance's descriptor since `submilli-engine` 0.6.8, where
// nothing else of the program holds it too (SUB-2848, row
// `nested-host-type-argument`).
import * as session from "submilli:session";
interface Box<T> {
  v: T;
}
function main(): number {
  return session.get<Box<Box<number>>>("k") === undefined ? 0 : 1;
}
