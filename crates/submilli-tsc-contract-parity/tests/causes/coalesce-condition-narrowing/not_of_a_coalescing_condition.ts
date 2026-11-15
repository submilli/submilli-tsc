// result: 212
// sites: 8
// `!(p ?? false)` as a condition: its true branch reads `p` as `null`, though
// `0` takes it too.
// Row `coalesce-condition-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function f(p: number | null): number {
  if (!(p ?? false)) {
    if (p) {
      return 4;
    }
    return 2;
  }
  return 1;
}
function main(): string {
  return String(f(0) + f(5) * 10 + f(null) * 100);
}
