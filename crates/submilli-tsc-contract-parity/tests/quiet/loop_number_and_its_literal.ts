// A loop whose junction is a `number` and a path brings `0`: part of it by
// the subtype relation (the walk's own subset test would tell them apart).
function f(): string {
  let x: number | boolean = true;
  let acc = "";
  let i = 0;
  while (i < 2) {
    i = i + 1;
    if (typeof x === "number") {
      acc = acc.concat(String(x + 1));
    }
    x = 0;
  }
  return acc;
}
function main(): string {
  return f();
}
