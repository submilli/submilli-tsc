// result: false
// `p ?? c` as a condition: after it, each `p` of `p || p` is read as `null`,
// though `false` takes that branch too.
// In `submilli` mode a `??` in a condition narrows nothing (row
// `coalesce-condition-narrowing`, O-128, PRF-026), so the script runs as
// JavaScript.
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
