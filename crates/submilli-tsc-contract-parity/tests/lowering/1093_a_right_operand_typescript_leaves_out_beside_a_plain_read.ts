// result: ab|k|x|z|q|3|3|5|number|n
// `??`, `||` and `&&` whose right operand is of no type of the operator's,
// as TypeScript leaves it out by the left one's, which nothing may have
// changed since (PRF-034): the left value, and a tree the back end
// compiles in a script that converts no value to a string.
type User = { name: string };
class Named {
  name = "x";
  own(): string | null {
    return this.name ?? null;
  }
}
function ofParameter(v: string): string | null {
  return v ?? null;
}
function ofUndefined(v: string): string | undefined {
  return v ?? undefined;
}
function ofProperty(user: User): string | null {
  return user.name ?? null;
}
function made(): string {
  return "z";
}
function ofCall(): string | null {
  return made() ?? null;
}
const trimmed = (text: string): string | undefined => text.trim() ?? undefined;
function ofNarrowed(s: string | null): number {
  if (s === null) {
    return 0;
  }
  const t = s ?? 5;
  return t.length;
}
function ofUnknown(s: string | null, other: unknown): number {
  if (s === null) {
    return 0;
  }
  return (s ?? other).length;
}
function ofLiteral(n: number): number {
  if (n === 5) {
    return n || "x";
  }
  return 0;
}
function ofTruth(n: number): string {
  if (n === 5) {
    const t = n || "x";
    return typeof t;
  }
  return "other";
}
function ofNull(n: number | null): string {
  if (n === null) {
    return (n && "x") === null ? "n" : "value";
  }
  return "number";
}
const digits = ["0", "1", "2", "3", "4", "5"];
function main(): string {
  return [
    (ofParameter("a") ?? "none") + (ofUndefined("b") ?? "none"),
    ofProperty({ name: "k" }) ?? "none",
    new Named().own() ?? "none",
    ofCall() ?? "none",
    trimmed(" q ") ?? "none",
    digits[ofNarrowed("abc")] ?? "none",
    digits[ofUnknown("abc", 1)] ?? "none",
    digits[ofLiteral(5)] ?? "none",
    ofTruth(5),
    ofNull(null),
  ].join("|");
}
