// result: 2 1
// An interface that extends the read-only view of a built-in class (INT-446,
// I-595, SUB-2636, row `readonly-class-base`), whose alias the back end reads
// through since `submilli-engine` 0.6.8.
interface Counts extends ReadonlyMap<string, number> {}
interface Names extends ReadonlySet<string> {}
function counted(m: Counts): number {
  return m.size + (m.get("a") ?? 0) - 1;
}
function named(s: Names): number {
  return s.has("a") ? s.size : 0;
}
function main(): string {
  return `${counted(new Map<string, number>([["a", 2]]))} ${named(new Set<string>(["a"]))}`;
}
