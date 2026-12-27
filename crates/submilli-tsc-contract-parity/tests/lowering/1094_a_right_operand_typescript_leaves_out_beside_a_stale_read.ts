// result: 0
// `??`, `||` and `&&` whose right operand is of no type of the operator's,
// beside a read another function changed after the test (PRF-034): the
// right operand as it is, of its own type, as in JavaScript, with no
// conversion to the type TypeScript gives. (A use that needs that type
// throws a `TypeError`: 1089.)
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
let s: string | null = "abc";
let n: number | null = 3;
let o: { a: number } | null = { a: 1 };
let b: boolean | null = true;
interface Box {
  v: { a: number } | null;
}
function clear(): void {
  s = null;
  n = null;
  o = null;
  b = null;
}
function set(): void {
  s = "abc";
  n = 3;
  o = { a: 1 };
  b = true;
}
function same(value: unknown): unknown {
  return value;
}
function clearBox(box: Box): void {
  box.v = null;
}
function yes(): boolean {
  return true;
}
function truths(box: Box, c: boolean): void {
  if (box.v !== null) {
    clearBox(box);
    check(!box.v && yes(), true, 10);
    check((c ? !box.v : false) && yes(), true, 11);
    check((yes(), !box.v) && yes(), true, 12);
    check(!!box.v || yes(), true, 13);
  }
  // (Any other value than a boolean, where TypeScript types the operator
  // `false`: a `TypeError`.)
  const other: Box = { v: { a: 1 } };
  let threw = false;
  if (other.v !== null) {
    clearBox(other);
    try {
      check(!other.v && 5, 5, 14);
    } catch (e) {
      threw = e instanceof TypeError;
    }
    check(threw, true, 16);
  }
}
function captured(): void {
  let text: string | null = "a";
  const empty = (): void => {
    text = null;
  };
  if (text !== null) {
    empty();
    check(text ?? 5, 5, 15);
    check((yes() ? text : "x") ?? 5, 5, 17);
    check((yes(), text) ?? 5, 5, 18);
    check((yes() && text) ?? 5, 5, 19);
    check(text ?? null ?? 5, 5, 20);
  }
}
function main(): number {
  if (s !== null) {
    clear();
    check(s ?? 5, 5, 1);
    check(same(s ?? 5), 5, 2);
    check((s ?? 12) === "12", false, 3);
  }
  set();
  if (n !== null) {
    clear();
    check(n ?? "q", "q", 4);
    check(typeof (n ?? "12"), "string", 5);
    check(n ?? null, null, 6);
  }
  set();
  if (o !== null) {
    clear();
    check(o ?? "q", "q", 7);
  }
  set();
  if (b === true) {
    clear();
    check(b || "q", "q", 8);
    check(b && "q", null, 9);
  }
  truths({ v: { a: 1 } }, true);
  captured();
  return failed;
}
