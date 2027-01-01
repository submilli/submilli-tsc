// result: bc atrueb
// A value TypeScript rules out by a `!` as the argument of the library's
// `slice` and `join` (INT-446, SUB-2828, rows `stale-negation` and
// `stale-library-values`), a cast failure before `submilli-engine` 0.6.8.
type User = { id: string; go: () => string };
const users: Record<string, User> = {};
class Log {
  static last = "";
  static cut(n: number): string { return "abc".slice(n); }
}
function cut(): string {
  return Log.cut(!users["z"] || 4);
}
function joined(): string {
  Log.last = !users["z"] || ";";
  return ["a", "b"].join(Log.last);
}
function main(): string {
  return `${cut()} ${joined()}`;
}
