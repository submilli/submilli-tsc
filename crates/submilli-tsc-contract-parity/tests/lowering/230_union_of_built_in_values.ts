// result: 0
// A member of a union of two built-in objects, or of a type parameter's
// object and a built-in one (INT-030): `typeof` does not tell them apart,
// so the value's property is read by name. Until `00c48549` (SUB-2341,
// INT-041's re-pin) the back end trapped at the read, row
// `union-built-in-field`.
function size(x: string[] | Uint8Array): number {
  return x.length;
}
function measure<T extends { length: number }>(x: T | string[]): number {
  return x.length;
}
function main(): number {
  if (size(["a", "b"]) !== 2) return 1;
  if (size(new Uint8Array(3)) !== 3) return 2;
  if (measure({ length: 3 }) !== 3) return 3;
  if (measure(["a"]) !== 1) return 4;
  return 0;
}
