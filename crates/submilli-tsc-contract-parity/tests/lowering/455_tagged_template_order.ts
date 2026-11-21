// result: tag:x|y|z:1,2
// console: tag
// console: a
// console: b
// console: receiver
// console: c
// A tagged template evaluates its tag, then its template object, then each
// substitution in order, then calls (INT-045): a member tag's receiver
// before the substitutions.
function t(s: readonly string[], a: number, b: number): string {
  return s.join("|") + ":" + a + "," + b;
}
function getTag(): (s: readonly string[], a: number, b: number) => string {
  console.log("tag");
  return t;
}
function a(): number {
  console.log("a");
  return 1;
}
function b(): number {
  console.log("b");
  return 2;
}
function receiver(): { f: (s: readonly string[], x: string) => string } {
  console.log("receiver");
  return { f: (s: readonly string[], x: string): string => s[0] + x };
}
function c(): string {
  console.log("c");
  return "c";
}
function main(): string {
  const r = getTag()`x${a()}y${b()}z`;
  const q = receiver().f`q${c()}`;
  return "tag:" + r + (q === "qc" ? "" : "!");
}
