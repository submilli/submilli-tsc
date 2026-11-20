// result: 0
// `delete` of an optional property of a primitive or an array held at an
// object type that declares it optional (INT-035): `toString` is no own
// property of the value (its prototype's), so nothing is removed, the
// `delete` is `true`, and the method still works.
function erase(o: { toString?: () => string }): boolean {
  return delete o.toString;
}
function main(): number {
  if (!erase(1) || !erase("abc") || !erase([1])) {
    return 1;
  }
  if (String(1) !== "1" || [1, 2].toString() !== "1,2") {
    return 2;
  }
  return 0;
}
