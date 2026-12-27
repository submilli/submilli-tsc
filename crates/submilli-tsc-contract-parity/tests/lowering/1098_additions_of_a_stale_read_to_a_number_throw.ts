// result: 0
// `text + 1` converts its `1` to a string, by TypeScript's type of `text`.
// Where `text` is a stale read that finds a number, JavaScript adds them; the
// value is held to its type and throws a `TypeError` the program catches,
// never a joined text (PRF-034, rows `narrowing-across-calls` and
// `path-narrowing-across-calls`). The same of `text += 1`, of a `++` of a
// bigint, which nothing converts, and through a value stored first. An object
// found where TypeScript reads a primitive throws as well: `+` converts one
// by its `valueOf`. (A template converts the value it finds, as JavaScript
// does, stored first or not.)
let failed = 0;
function thrown(use: () => unknown, id: number): void {
  try {
    const got = use();
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  } catch (error) {
    if (!(error instanceof TypeError)) {
      console.log(id, String(error));
      failed = failed === 0 ? id : failed;
    }
  }
}
interface Box {
  s: string | number;
  i: bigint | string;
}
function change(b: Box): void {
  b.s = 5;
  b.i = "7";
}
class Money {
  cents: number;
  constructor(cents: number) {
    this.cents = cents;
  }
  valueOf(): number {
    return this.cents;
  }
  toString(): string {
    return "$5";
  }
}
interface Priced {
  v: number | Money;
  s: string | Money;
}
function price(p: Priced): void {
  p.v = new Money(500);
  p.s = new Money(500);
}
let g: string | number = "a";
function setG(): void {
  g = 5;
}
function main(): number {
  thrown(() => {
    const b: Box = { s: "a", i: 1n };
    if (typeof b.s === "string") {
      change(b);
      return b.s + 1;
    }
    return "no";
  }, 1);
  thrown(() => {
    const b: Box = { s: "a", i: 1n };
    if (typeof b.s === "string") {
      change(b);
      return 1 + b.s;
    }
    return "no";
  }, 2);
  thrown(() => {
    const b: Box = { s: "a", i: 1n };
    if (typeof b.s === "string") {
      change(b);
      return (b.s += 1);
    }
    return "no";
  }, 3);
  thrown(() => {
    g = "a";
    setG();
    return g + 1;
  }, 4);
  thrown(() => {
    g = "a";
    setG();
    g += 1;
    return g;
  }, 5);
  thrown(() => {
    const b: Box = { s: "a", i: 1n };
    if (typeof b.s === "string") {
      change(b);
      const text = b.s;
      return text + 1;
    }
    return "no";
  }, 6);
  thrown(() => {
    const b: Box = { s: "a", i: 1n };
    if (typeof b.i === "bigint") {
      change(b);
      return ++b.i;
    }
    return "no";
  }, 7);
  thrown(() => {
    const b: Box = { s: "a", i: 1n };
    if (typeof b.i === "bigint") {
      change(b);
      return b.i++;
    }
    return "no";
  }, 8);
  const b: Box = { s: "a", i: 1n };
  if (typeof b.s === "string") {
    change(b);
    const text = b.s;
    if (`${text}${text}` !== "55") {
      failed = 10;
    }
  }
  thrown(() => {
    const p: Priced = { v: 1, s: "a" };
    if (typeof p.v === "number") {
      price(p);
      return "total " + p.v;
    }
    return "no";
  }, 11);
  const p: Priced = { v: 1, s: "a" };
  if (typeof p.s === "string") {
    price(p);
    const text = p.s;
    if (`total ${text}` !== "total $5") {
      failed = 12;
    }
  }
  thrown(() => {
    const p: Priced = { v: 1, s: "a" };
    let text = "total ";
    if (typeof p.v === "number") {
      price(p);
      text += p.v;
    }
    return text;
  }, 13);
  // (The value has its type: nothing is thrown.)
  const kept: Box = { s: "a", i: 1n };
  if (typeof kept.s === "string" && typeof kept.i === "bigint") {
    const held = kept.s + 1 + kept.i;
    kept.s += 1;
    kept.i++;
    if (held !== "a11" || kept.s !== "a1" || kept.i !== 2n) {
      console.log(9, held, kept.s, String(kept.i));
      failed = 9;
    }
  }
  return failed;
}
