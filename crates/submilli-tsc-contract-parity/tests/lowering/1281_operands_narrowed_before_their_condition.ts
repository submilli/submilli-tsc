// result: 0
// A condition's operand that a test before it narrowed (PRF-111, I-1196),
// and one of an index signature: the condition narrows by what it is there.
type O = { m: boolean | "x" };
let mode: boolean | "x" = false;
function flip(): void {
  mode = "x";
}
function tag(m: boolean | "x", x: string | number): string {
  if (typeof m === "boolean") {
    switch (true) {
      case m || typeof x === "string":
        break;
      default:
        return x.toFixed(1);
    }
  }
  return "s";
}
function left(m: boolean | "x", x: string | number): string {
  if (m === "x") {
    return "x";
  }
  switch (true) {
    case m || typeof x === "string":
      break;
    default:
      return x.toFixed(1);
  }
  return "s";
}
function stale(x: string | number): string {
  if (mode === "x") {
    return "q";
  }
  flip();
  switch (true) {
    case mode || typeof x === "string":
      return "b";
    default:
      return typeof x;
  }
}
function aliased(o: O, p: O, x: string | number): string {
  if (o.m === "x") {
    return "q";
  }
  p.m = "x";
  switch (true) {
    case o.m || typeof x === "string":
      return "b";
    default:
      return typeof x;
  }
}
function compared(m: boolean | "x", w: boolean | "x", x: string | number): string {
  if (m === (m = w, false)) {
    switch (true) {
      case m || typeof x === "string":
        return "b";
      default:
        return typeof x;
    }
  }
  return "n";
}
type A = { a: number };
type B = { b: number };
function both(m: A | 0 | true, y: B | true, x: string | number): string {
  switch (m) {
    case y: {
      switch (true) {
        case m || typeof x === "string":
          return "b";
        default:
          return typeof x;
      }
    }
  }
  return "n";
}
function keyed(m: Record<string, boolean>, k: string, x: string | number): string {
  switch (true) {
    case m[k] || typeof x === "string":
      break;
    default:
      return x.toFixed(1);
  }
  return "s";
}
function main(): number {
  if (tag(false, 2) + tag(true, 1) + tag("x", "a") + tag(false, "b") !== "2.0sss") return 1;
  if (left(false, 2) + left(true, 1) + left("x", 1) !== "2.0sx") return 2;
  const o: O = { m: false };
  if (stale("s") + aliased(o, o, "s") + aliased({ m: false }, { m: true }, 1) !== "stringstringnumber") return 3;
  if (keyed({ a: false }, "a", 2) + keyed({ a: true }, "a", 1) !== "2.0s") return 4;
  const ab = { a: 1, b: 2 };
  if (compared(false, "x", "s") + both(ab, ab, "s") !== "stringstring") return 5;
  return 0;
}
