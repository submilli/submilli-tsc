// throws: TypeError
// A `!` call by a key of several names of a field that holds no function
// (INT-085, D-507, I-413): the `!` asserts it present and throws a
// `TypeError` (O-42; JavaScript throws one at the call).
class P {
  v = 3;
  a?: () => number;
  b(): number {
    return this.v;
  }
}
function call(o: P, k: "a" | "b"): number {
  return o[k]!();
}
function main(): number {
  return call(new P(), "b") + call(new P(), "a");
}
