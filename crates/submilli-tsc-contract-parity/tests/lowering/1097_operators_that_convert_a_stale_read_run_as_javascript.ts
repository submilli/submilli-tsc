// result: 0
// An operator that converts its operand converts the value a stale read
// finds, not the one TypeScript's narrowing names (PRF-034, rows
// `narrowing-across-calls` and `path-narrowing-across-calls`): a template of
// two numbers read as strings joins them, `++` of a string read as a number
// adds one to what the string spells, and the value a postfix update gives is
// that number.
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
interface Box {
  s: string | number;
  t: string | number;
  n: number | string;
}
function change(b: Box): void {
  b.s = 1;
  b.t = 2;
  b.n = "7";
}
let g: number | string = 1;
function setG(): void {
  g = "7";
}
class Held {
  #n: number | string = 1;
  static s: number | string = 1;
  set(): void {
    this.#n = "7";
    Held.s = "7";
  }
  before(): unknown {
    if (typeof this.#n === "number") {
      this.set();
      return ++this.#n;
    }
    return "no";
  }
  after(): unknown {
    if (typeof this.#n === "number") {
      this.set();
      return this.#n++;
    }
    return "no";
  }
  static before(): unknown {
    Held.s = 1;
    new Held().set();
    return ++Held.s;
  }
}
function templates(b: Box): void {
  if (typeof b.s === "string" && typeof b.t === "string") {
    change(b);
    check(`${b.s}${b.t}`, "12", 1);
    check(`${b.s}`, "1", 2);
    check(`${b.s}${b.t}${b.s}`, "121", 3);
    check(`${b.s}-${b.t}`, "1-2", 4);
    check(`${true ? b.s : ""}${b.t || "z"}`, "12", 6);
  } else {
    check("no", "yes", 7);
  }
}
function plusOf(b: Box): void {
  if (typeof b.s === "string") {
    change(b);
    // (An operand that is a string whatever `b.s` holds.)
    check("a" + b.s, "a1", 10);
    check(b.s + "a", "1a", 11);
    check(`${b.s}` + 1, "11", 12);
    check(typeof b.s + 1, "number1", 13);
  }
}
function updates(): void {
  const b: Box = { s: "a", t: "b", n: 1 };
  if (typeof b.n === "number") {
    change(b);
    check(++b.n, 8, 20);
    check(b.n, 8, 21);
  }
  const c: Box = { s: "a", t: "b", n: 1 };
  if (typeof c.n === "number") {
    change(c);
    check(c.n++, 7, 22);
    check(c.n, 8, 23);
  }
  const d: Box = { s: "a", t: "b", n: 1 };
  if (typeof d.n === "number") {
    change(d);
    check(--d.n, 6, 24);
    check(d.n--, 6, 25);
    check(d.n, 5, 26);
  }
  g = 1;
  setG();
  check(++g, 8, 27);
  g = 1;
  setG();
  check(g++, 7, 28);
  check(g, 8, 29);
  let local: number | string = 1;
  const setLocal = (): void => {
    local = "7";
  };
  if (typeof local === "number") {
    setLocal();
    check(++local, 8, 30);
  }
  check(new Held().before(), 8, 31);
  check(new Held().after(), 7, 32);
  check(Held.before(), 8, 33);
  const e: Box = { s: "a", t: "b", n: 1 };
  if (typeof e.n === "number") {
    change(e);
    let n: number = e.n;
    check(++n, 8, 34);
  }
}
// A member of a narrowed object, which another function replaced.
type Shape = { kind: "n"; x: number } | { kind: "s"; x: string };
interface Holder {
  s: Shape;
}
function replace(h: Holder): void {
  h.s = { kind: "s", x: "7" };
}
function members(): void {
  const a: Holder = { s: { kind: "n", x: 1 } };
  if (a.s.kind === "n") {
    replace(a);
    check(a.s.x++, 7, 40);
    check(a.s.x, 8, 41);
  }
  const b: Holder = { s: { kind: "n", x: 1 } };
  if (b.s.kind === "n") {
    replace(b);
    check(`${b.s.x}!`, "7!", 42);
    check("n" + b.s.x, "n7", 43);
  }
}
// A stale value stored where its type says a number: each update converts it.
class Counter {
  #n: number;
  constructor(n: number) {
    this.#n = n;
  }
  next(): number {
    return this.#n++;
  }
}
class Tally {
  n: number;
  constructor(n: number) {
    this.n = n;
  }
  bump(): void {
    this.n++;
  }
}
function stored(): void {
  const b: Box = { s: "a", t: "b", n: 1 };
  if (typeof b.n === "number") {
    change(b);
    const c = new Counter(b.n);
    check(c.next(), 7, 50);
    check(c.next(), 8, 51);
    const t = new Tally(b.n);
    t.bump();
    t.bump();
    check(t.n, 9, 52);
    const o = { n: b.n };
    o.n++;
    check(o.n, 8, 53);
    const q = { n: b.n };
    --q.n;
    check(q.n, 6, 54);
  }
}
function main(): number {
  members();
  stored();
  templates({ s: "a", t: "b", n: 1 });
  plusOf({ s: "a", t: "b", n: 1 });
  updates();
  return failed;
}
