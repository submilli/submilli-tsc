// result: empty
// `!b.v || …` past a call that clears `b.v`, which TypeScript narrows to an
// object: JavaScript's `!null` is `true`, and the
// operator is of a type that holds it (PRF-034).
interface Box {
  v: { a: number } | null;
}
function clear(b: Box): boolean {
  b.v = null;
  return true;
}
function no(): boolean {
  return false;
}
function main(): string {
  const b: Box = { v: { a: 1 } };
  if (b.v !== null) {
    clear(b);
    return !b.v || no() ? "empty" : "full";
  }
  return "no";
}
