// throws: SyntaxError
// console: tag
// console: 1
// console: parse {
// A tagged template whose tag throws (INT-045), after the tag and its
// substitutions are evaluated: `JSON.parse` of the template's first
// string, which is no JSON.
function fails(s: readonly string[], x: number): number {
  console.log("parse " + s[0]);
  const parsed: unknown = JSON.parse(s[0]);
  return typeof parsed === "number" ? parsed + x : x;
}
function getTag(): (s: readonly string[], x: number) => number {
  console.log("tag");
  return fails;
}
function sub(): number {
  console.log("1");
  return 1;
}
function main(): number {
  return getTag()`{${sub()}`;
}
