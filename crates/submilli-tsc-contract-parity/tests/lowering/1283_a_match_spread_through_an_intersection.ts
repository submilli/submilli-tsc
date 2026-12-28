// result: 0
// The elements of a regex match past an intersection and a type parameter
// (PRF-111, I-932): a group that took no part is `undefined`.
function parameter<T>(m: T & RegExpMatchArray): (string | undefined)[] {
  return [...m];
}
function below<T extends RegExpMatchArray>(m: T): (string | undefined)[] {
  return ["-", ...m];
}
function either<T, U>(m: (T & RegExpMatchArray & U) | string[]): (string | undefined)[] {
  return [...m];
}
function strings<T>(m: T & string[]): string[] {
  return [...m];
}
function main(): number {
  const m = "a".match(/(b)?a/);
  if (m === null) return 1;
  if (parameter(m).map(String).join() !== "a,undefined") return 2;
  if (below(m).map(String).join() !== "-,a,undefined") return 3;
  if (either(m).map(String).join() + either(["q"]).join() !== "a,undefinedq") return 4;
  if (strings(["z", "y"]).join() !== "z,y") return 5;
  return 0;
}
