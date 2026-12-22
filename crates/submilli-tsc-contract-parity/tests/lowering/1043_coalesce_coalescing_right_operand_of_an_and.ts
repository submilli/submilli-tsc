// result: 212
// `true && (p ?? false)` as a condition: its false branch reads `p` as
// `null`, though `0` takes it too.
// In `submilli` mode a `??` in a condition narrows nothing (row
// `coalesce-condition-narrowing`, O-128, PRF-026), so the script runs as
// JavaScript.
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
