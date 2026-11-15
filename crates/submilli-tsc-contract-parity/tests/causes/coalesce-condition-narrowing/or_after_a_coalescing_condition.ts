// result: false
// sites: 11
// `p ?? c` as a condition: after it, each `p` of `p || p` is read as `null`,
// though `false` takes that branch too.
// Row `coalesce-condition-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function f(c: boolean, p: boolean | null): string {
  let acc = "";
  if (p ?? c) {
    return acc;
  }
  const k = p || p;
  return acc.concat(String(k));
}
function main(): string {
  return f(false, false);
}
