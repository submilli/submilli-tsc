// result: else
// sites: 6
// `(u || sn) && …` with `u: unknown`, whose falsy part the pin drops.
// Row `and-falsy-operand` of docs/divergences.md §7: the back end runs it otherwise.
function f(sn: string | null, u: unknown): string {
  if ((u || sn) && sn !== null) {
    return "then";
  }
  return "else";
}
function main(): string {
  return f("", "");
}
