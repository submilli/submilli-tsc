// result: 212
// sites: 10
// `true && (p ?? false)` as a condition: its false branch reads `p` as
// `null`, though `0` takes it too.
// Row `coalesce-condition-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function f(p: number | null): number {
  if (true && (p ?? false)) {
    return 1;
  } else {
    if (p) {
      return 4;
    }
    return 2;
  }
}
function main(): string {
  return String(f(0) + f(5) * 10 + f(null) * 100);
}
