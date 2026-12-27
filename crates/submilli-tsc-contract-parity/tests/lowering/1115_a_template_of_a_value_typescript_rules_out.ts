// result: 0
// A right operand TypeScript leaves out that names its left one, narrowed to
// `never` there: a template of it, which TypeScript types `never` too, is a
// string where it is reached (PRF-034, round 3).
type State = "open" | "closed";
const NAMES = { a: "Ann", b: "Bob" } as const;
const LABELS: Record<State, "Open" | "Closed"> = { open: "Open", closed: "Closed" };
let failed = 0;
let current: State | null = "open";
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function clear(): void {
  current = null;
}
function nullish(state: State): string {
  const label = state ?? `unknown ${state}`;
  return label;
}
function falsy(state: State): string {
  const label = state || `unknown ${state}`;
  return label;
}
function generic<T extends string>(text: T, c: boolean): string {
  const label = text ?? (c ? `x${text}` : `y${text}`);
  return label;
}
function table(key: "a" | "b", state: State): string {
  const name = NAMES[key] ?? `no ${NAMES[key]}`;
  const label = LABELS[state] ?? `bad ${state}`;
  const all = [state ?? `none ${state}`, name, label];
  return all.join();
}
function tested(text: `p${string}`): number {
  return (text ?? `${text}`) ? 1 : 2;
}
function stale(): string {
  if (current === "open") {
    clear();
    const label = current || `unknown ${current}`;
    return label;
  }
  return "";
}
function spread<T>(items: T[], names: string[], ok: true): string {
  const all = names ?? [...items];
  if (ok || [...[items]]) {
    return all.join();
  }
  return "";
}
function beside(state: State, verbose: boolean, on: true, n: number): string {
  const quiet = state || (verbose && `unknown ${state}`);
  const kept = state ?? (on && `unknown ${state}`);
  const either = state || (verbose ? on : `unknown ${state}`);
  const count = state || (verbose ? n : `unknown ${state}`);
  const deep = state ?? (verbose && (on && `unknown ${state}`));
  return [String(quiet), String(kept), String(either), String(count), String(deep)].join();
}
function reached(verbose: boolean, n: number): string {
  if (current !== "closed") {
    return "";
  }
  clear();
  if (current || (verbose && `unknown ${current}`)) {
    const label = current || (verbose && `unknown ${current}`);
    return String(label);
  }
  return String(current || (n > 5 ? n : `unknown ${current}`));
}
function refused(verbose: boolean, n: number): string {
  current = "closed";
  try {
    return reached(verbose, n);
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "other";
  }
}
function main(): number {
  check(nullish("open"), "open", 1);
  check(falsy("closed"), "closed", 2);
  check(generic("t", true), "t", 3);
  check(table("a", "closed"), "closed,Ann,Closed", 4);
  check(tested("pq"), 1, 5);
  check(stale(), "unknown null", 6);
  check(spread([1], ["a", "b"], true), "a,b", 7);
  check(beside("open", true, true, 3), "open,open,open,open,open", 8);
  check(refused(true, 3), "unknown null", 9);
  check(refused(false, 9), "9", 10);
  return failed;
}
