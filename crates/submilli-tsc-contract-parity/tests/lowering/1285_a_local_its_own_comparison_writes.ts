// result: 0
// A local that the right side of its own comparison writes, which TypeScript
// narrows by the value it had before (PRF-111, I-954), where the value comes
// from an array: each use is JavaScript's.
function shown(v: number | string, w: number | string): string {
  let c = v;
  if (c === (c = w, "a")) {
    return `${typeof c}:${String(c)}`;
  }
  return "no";
}
function called(v: string | undefined, w: string | undefined): string {
  let c = v;
  if (c === (c = w, "a")) {
    return c.toUpperCase();
  }
  return "no";
}
type P = { a: number };
type Q = { a: number; b: number };
function switched(x: P | string | undefined, y: Q): string {
  switch (x) {
    case y:
      return String(x.a);
    case undefined:
      return "u";
    default:
      return typeof x;
  }
}
function main(): number {
  const values: (number | string)[] = ["a", "b", 5];
  let seen = "";
  for (const v of values) {
    for (const w of values) {
      seen += shown(v, w) + " ";
    }
  }
  if (seen !== "string:a string:b number:5 no no no no no no ") return 1;
  const maybe: (string | undefined)[] = ["a", undefined];
  let caught = "";
  for (const v of maybe) {
    for (const w of maybe) {
      try {
        caught += called(v, w) + " ";
      } catch (error) {
        caught += error instanceof TypeError ? "TypeError " : "other ";
      }
    }
  }
  if (caught !== "A TypeError no no ") return 2;
  const o = { a: 1, b: 2 };
  if (switched(o, o) + switched(undefined, o) + switched("s", o) + switched({ a: 3 }, o) !== "1ustringobject") return 3;
  return 0;
}
