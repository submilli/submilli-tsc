// result: full
// `!b.v && …` past a call that fills `b.v`, which TypeScript narrows to
// `null`: JavaScript's `!7` is `false`, and the
// operator is of a type that holds it (PRF-034).
interface Box {
  v: number | null;
}
function fill(b: Box): boolean {
  b.v = 7;
  return true;
}
function yes(): boolean {
  return true;
}
function main(): string {
  const b: Box = { v: null };
  if (b.v === null) {
    fill(b);
    return !b.v && yes() ? "empty" : "full";
  }
  return "no";
}
