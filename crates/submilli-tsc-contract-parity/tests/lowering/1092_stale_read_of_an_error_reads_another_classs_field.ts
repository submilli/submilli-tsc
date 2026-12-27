// result: undefined
// As `1091`, of an `Error`: JavaScript reads `undefined`, and the back
// end's read of the message traps (SUB-2824; row `stale-class-read`).
class D {
  constructor(public d: string) {}
}
let held: Error | D = new Error("a");
function swap(): void {
  held = new D("d");
}
function main(): string {
  if (held instanceof Error) {
    swap();
    return `${held.message}`;
  }
  return "no";
}
