// result: 0
// `x instanceof Uint8Array` is the contract's `InstanceOf` of the byte
// array type (INT-120, D-666): true for a byte array, false for an array
// of numbers, an object or a primitive, and it narrows as TypeScript does.
function isBytes(x: unknown): boolean { return x instanceof Uint8Array; }
function size(x: number[] | Uint8Array): number {
  if (x instanceof Uint8Array) { return x.byteLength + 100; }
  return x.length;
}
function first(x: string | Uint8Array): number {
  return x instanceof Uint8Array ? x[0] : x.length;
}
function notBytes(x: object): boolean { return !(x instanceof Uint8Array); }
function main(): number {
  const bytes = new Uint8Array([4, 5, 6]);
  if (!isBytes(bytes)) { return 1; }
  if (isBytes([1, 2])) { return 2; }
  if (isBytes({ length: 1 })) { return 3; }
  if (isBytes("bytes")) { return 4; }
  if (isBytes(7)) { return 5; }
  if (isBytes(undefined)) { return 6; }
  if (size(bytes) !== 103) { return 7; }
  if (size([1, 2]) !== 2) { return 8; }
  if (first(bytes) !== 4) { return 9; }
  if (first("ab") !== 2) { return 10; }
  if (notBytes(bytes)) { return 11; }
  if (!notBytes([])) { return 12; }
  return 0;
}
