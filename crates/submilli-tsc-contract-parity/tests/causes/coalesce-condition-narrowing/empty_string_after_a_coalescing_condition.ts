// result: 3
// sites: 10
// `name ?? false` as a condition: after it, `name` is read as `undefined`,
// though `""` takes that branch too.
// Row `coalesce-condition-narrowing` of docs/divergences.md §7: the back end runs it otherwise.
function f(name: string | undefined): number {
  if (name ?? false) {
    return 1;
  }
  return name === undefined ? 2 : 3;
}
function main(): string {
  return String(f(""));
}
