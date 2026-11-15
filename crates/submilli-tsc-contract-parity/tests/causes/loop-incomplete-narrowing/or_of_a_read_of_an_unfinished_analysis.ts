// result: sa,0,7,0,7,
// sites: 18
// `x! || id(7)` with `x: "a" | 0 | null`, whose `x` is read as `"a"` though
// the loop assigns `0`.
// Row `loop-incomplete-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function id<T>(v: T): T {
  return v;
}
function f(c: boolean): string {
  let x: "a" | 0 | null = "a";
  let acc = "";
  let i = 0;
  while (i < 3) {
    i = i + 1;
    if (typeof x === "string") {
      acc = acc.concat("s");
    }
    acc = acc.concat(String(x!), ",");
    if (typeof x === "number") {
      const t = x! || id(7);
      acc = acc.concat(String(t), ",");
    }
    if (c) {
      x = 0;
    }
  }
  return acc;
}
function main(): string {
  return f(true);
}
