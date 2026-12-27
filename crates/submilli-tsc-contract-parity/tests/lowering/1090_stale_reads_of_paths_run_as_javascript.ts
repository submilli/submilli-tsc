// result: 0
// Reads of properties a call or a write changed after the test (PRF-034,
// row `path-narrowing-across-calls`), used where any value is taken: the
// value the property holds, as in JavaScript.
let failed = 0;
function check(got: unknown, expected: string, id: number): void {
  if (String(got) !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
interface Box {
  v?: number | null;
  o?: { n: number };
}
function clear(b: Box): void {
  b.v = null;
  b.o = undefined;
}
function box(): Box {
  return { v: 1, o: { n: 1 } };
}
class Node1 {
  next: Node1 | null = null;
  #open = true;
  static count: number | null = 1;
  advance(): void {
    this.next = null;
    this.#open = false;
    Node1.count = null;
  }
  walk(): string {
    if (this.next !== null) {
      this.advance();
      if (this.next === null) {
        return "end";
      }
      return "more";
    }
    return "none";
  }
  opened(): string {
    if (this.#open) {
      this.advance();
      return this.#open ? "open" : "closed";
    }
    return "none";
  }
  static counted(): string {
    this.count = 1;
    new Node1().advance();
    return String(this.count ?? "none");
  }
}
function main(): number {
  let b = box();
  if (b.v !== null && b.v !== undefined && b.o) {
    clear(b);
    check(b.v ?? 9, "9", 1);
    check(b.v || 9, "9", 2);
    check(b.v && 9, "null", 3);
    check(b.v === null ? "gone" : "there", "gone", 4);
    check(typeof b.v, "object", 5);
    check(`${b.v}`, "null", 6);
    check((b.o ?? { n: 5 }).n, "5", 7);
    check((b.o || { n: 6 }).n, "6", 8);
    check(b.o ? "there" : "gone", "gone", 9);
    check(!b.o && b.v === null, "true", 18);
    b.v ??= 4;
    check(b.v, "4", 10);
  }
  b = box();
  if (b.v) {
    clear(b);
    b.v ||= 3;
    check(b.v, "3", 11);
  }
  b = box();
  if (b.v) {
    delete b["v"];
    check(b.v ?? 9, "9", 12);
  }
  const node = new Node1();
  node.next = new Node1();
  check(node.walk(), "end", 13);
  check(new Node1().opened(), "closed", 14);
  check(Node1.counted(), "none", 15);
  const key = (k: "v" | "o", at: Box): string => {
    if (at[k]) {
      clear(at);
      return String(at[k] ?? "none");
    }
    return "no";
  };
  check(key("v", box()), "none", 16);
  let kind: { k: "a" | "b" } = { k: "a" };
  const flip = (): void => {
    kind.k = "b";
  };
  if (kind.k === "a") {
    flip();
    switch (kind.k) {
      case "a":
        check("a", "b", 17);
        break;
      default:
        break;
    }
  }
  return failed;
}
