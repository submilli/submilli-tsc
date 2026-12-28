// result: 0
// The arguments of a call in a static member that reads `this`, kept as a
// list the member's own body and its copies share (INT-132, D-1252): each
// body's `this`, whichever body runs, once each and in the order written.
interface Join {
  join(a: string, b?: string, ...rest: string[]): string;
}
interface Call {
  (a: string, b?: string): string;
}
const log: string[] = [];
const o: Join = {
  join: (a: string, b?: string, ...rest: string[]): string =>
    a + String(b).slice(0, 1) + rest.join("-"),
};
const c: Call = (a: string, b?: string): string => a + String(b).slice(0, 1);
function free(a: string, ...rest: string[]): string {
  return a + rest.join("+");
}
function seen(text: string): string {
  log.push(text);
  return text;
}
class Box {
  text: string;
  constructor(text: string, more?: string) {
    this.text = text + String(more).slice(0, 1);
  }
}
class A {
  static name0 = "A";
  static key(): string {
    return seen("a");
  }
  static keys(): string[] {
    return [seen("x"), "y"];
  }
  static method(s: string): string {
    return o.join(this.key() + s);
  }
  static spread(): string {
    return o.join(seen("1"), ...this.keys());
  }
  static nested(s: string): string {
    return o.join(c(this.key()), o.join(free(s, this.name0)));
  }
  static closure(s: string): string {
    const local = this.key();
    const f = (t: string): string => o.join(this.name0 + t + local + s);
    return f("t");
  }
  static called(s: string): string {
    const f = (): string => free(s, this.key());
    return f() + new Box(this.name0).text;
  }
  static optional(join: Join | null): string {
    return join?.join(this.key(), this.name0) ?? "none";
  }
  static writes(s: string): string {
    let n = 0;
    const f = (): string => c((n++, this.key() + n));
    return o.join((n++, s + this.key()), String(n), String(++n) + this.name0) + f() + n;
  }
  static first(all: string[]): string {
    const one = all[0];
    if (one === undefined) return this.name0;
    return c(one) + c(this.key(), one);
  }
  static rest(...all: string[]): string {
    return this.name0 + all.join("");
  }
  static own(s: string): string {
    return this.rest(this.key(), s) + this.rest();
  }
}
class B extends A {
  static override name0 = "B";
  static override key(): string {
    return seen("b");
  }
  static override keys(): string[] {
    return [seen("z")];
  }
}
class C extends B {
  static override key(): string {
    return seen("c") + super.key();
  }
}
function ran(): string {
  return log.splice(0).join("");
}
function main(): number {
  if (A.method("1") + B.method("2") + C.method("3") + ran() !== "a1ub2ucb3uabcb") return 1;
  if (B.method("1") + ran() !== "b1ub") return 2;
  if (A.spread() + B.spread() + ran() !== "1xy1z1x1z") return 3;
  if (A.nested("s") + C.nested("s") + ran() !== "auscbusacb") return 4;
  if (A.closure("s") + C.closure("s") + ran() !== "AtasuBtcbsuacb") return 5;
  if (A.called("s") + C.called("s") + ran() !== "saAuscbBuacb") return 6;
  if (B.optional(null) + ran() !== "none") return 7;
  if (A.optional(o) + B.optional(o) + ran() !== "aAbBab") return 8;
  if (A.own("s") + C.own("s") + ran() !== "AasABcbsBacb") return 9;
  if (A.writes("s") + C.writes("s") + ran() !== "sa12Aa3u3scb12Bcb3u3aacbcb") return 10;
  if (A.first([]) + A.first(["1"]) + C.first(["2"]) + ran() !== "A1ua12ucb2acb") return 11;
  return 0;
}
