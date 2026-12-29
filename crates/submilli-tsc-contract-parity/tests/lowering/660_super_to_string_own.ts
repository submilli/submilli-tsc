// result: Error: x|own|Error: w
// `super.toString()` through `Error` (INT-070, CD-021 (c)) is
// `Error.prototype.toString` on the instance, whatever own `toString` the
// instance has: a field over it, or a write (`Object.assign`, since an
// assignment of the method is rejected: PRF-024, D-949, row
// `method-slot-write`). Upstream defect, row
// `super-to-string-own` (I-390, SUB-2504): the back end calls the own one.
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method.
class E extends Error {
  toString = (): string => "own";
  s(): string {
    return super.toString();
  }
}
class W extends Error {
  s(): string {
    return super.toString();
  }
}
function main(): string {
  const w = new W("w");
  Object.assign(w, { toString: (): string => "own" } as object);
  return [new E("x").s(), new E("y").toString(), w.s()].join("|");
}
