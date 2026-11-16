// result: 0
// A call of a property that holds a function, where the checker narrowed
// the property to the function (INT-030): the field's narrowed read,
// called.
function seven(): number {
  return 7;
}
type O = { f?: () => number; g: (() => number) | null };
function call(o: O): number {
  let s = 0;
  if (o.f) {
    s = s + o.f();
  }
  if (o.g !== null) {
    s = s + o.g();
  }
  return s;
}
function main(): number {
  if (call({ f: seven, g: seven }) !== 14) return 1;
  if (call({ g: null }) !== 0) return 2;
  return 0;
}
