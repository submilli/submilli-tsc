// result: 7 3 undefined
// A tested cast of a byte array to its intersection with an object type
// (PRF-396, row `cast-adds-optional-member`): the array has no `x`, and is of
// the type. An upstream defect (SUB-2816, I-1434): the back end asks the
// object part of a value that is no object of the script's.
function read(u: Uint8Array): string {
  const t = u as Uint8Array & { x?: 1 };
  return t[0] + " " + t.length + " " + t.x;
}
function main(): string {
  return read(new Uint8Array([7, 0, 0]));
}
