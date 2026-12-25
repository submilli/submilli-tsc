// result: TypeError TypeError
// A private static and a static auto-accessor's storage read before their
// initializers have run, through a function a static initializer calls
// (INT-130; no TS2729, which reports a direct read only): JavaScript
// throws a `TypeError` (the class has no such private name yet), and so
// does the back end since the engine 0.6.7 (SUB-2659, I-641; row
// `private-static-early-read`).
function attempt(run: () => number): string {
  try {
    return String(run());
  } catch (e) {
    return e instanceof TypeError ? "TypeError" : "other";
  }
}
class Counted {
  static first: string = attempt(() => Counted.peek());
  static #s = 1;
  static peek(): number {
    return Counted.#s;
  }
}
class Stored {
  static first: string = attempt(() => Stored.s);
  static accessor s = 1;
}
function main(): string {
  return Counted.first + " " + Stored.first;
}
