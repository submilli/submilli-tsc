// A read after a `??` condition that a later `typeof` test governs.
function f(x: number | null): string {
  let acc = "";
  if (x ?? false) {
    acc = "c";
  }
  if (typeof x === "number") {
    return acc.concat(String(x + 1));
  }
  return acc.concat("n");
}
function main(): string {
  return f(0).concat(f(null), f(3));
}
