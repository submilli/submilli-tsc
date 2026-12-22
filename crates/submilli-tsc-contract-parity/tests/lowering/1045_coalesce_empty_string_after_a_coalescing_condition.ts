// result: 3
// `name ?? false` as a condition: after it, `name` is read as `undefined`,
// though `""` takes that branch too.
// In `submilli` mode a `??` in a condition narrows nothing (row
// `coalesce-condition-narrowing`, O-128, PRF-026), so the script runs as
// JavaScript.
function f(name: string | undefined): number {
  if (name ?? false) {
    return 1;
  }
  return name === undefined ? 2 : 3;
}
function main(): string {
  return String(f(""));
}
