// result: 0
// An element of a regex match array through a type parameter's bound, by a
// number and by a key that may name a member (INT-033, I-167): the read
// of the bound's view. The back end at the pin reads the element of the
// view by name (SUB-2296).
function at<T extends RegExpMatchArray>(m: T, i: number): string | undefined {
  return m[i];
}
function keyed<T extends RegExpMatchArray>(m: T, k: "length" | 0): number | string {
  return m[k];
}
function main(): number {
  const m = "ab".match(new RegExp("b"))!;
  if (at(m, 0) !== "b") {
    return 1;
  }
  if (keyed(m, "length") !== 1 || keyed(m, 0) !== "b") {
    return 2;
  }
  return 0;
}
