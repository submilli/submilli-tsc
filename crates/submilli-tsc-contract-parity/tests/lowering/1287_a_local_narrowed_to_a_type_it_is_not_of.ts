// result: 0
// A local that the right side of its own comparison writes (PRF-111, I-954),
// where no value comes through an array, a field or a callback: a use of a
// value of another type is JavaScript's too.
function shown(v: number | string, w: number | string): string {
  let c = v;
  if (c === (c = w, "a")) {
    return typeof c;
  }
  return "no";
}
function main(): number {
  return shown("a", "b") === "string" && shown("a", 5) === "number" ? 0 : 1;
}
