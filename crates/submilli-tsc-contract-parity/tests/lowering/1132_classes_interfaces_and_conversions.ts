// warns: `toString` of the type `(radix: number) => string` is not used by string conversion, which calls `toString(): string`
// result: 5 3 1 2|undefined|rundefined s7 r16|42 7 true|4
// The accepted side of PRF-008's rows: a setter written and never read,
// interfaces that merge and a class that implements them, static fields of an
// initializer (`undefined` too), a `toString` conversions call with no
// argument (D-1067) and one called by name alone, and `this` in each member
// of a class, past an arrow function and in a static block.
class W {
  v = 1;
  set w(n: number) {
    this.v = n;
  }
}
class Sink extends W {}
function pour(sink: W): void {
  sink.w = 5;
}
interface I {
  a: number;
}
interface I {
  b: number;
}
class Both implements I {
  a = 1;
  b = 2;
}
class S {
  static x: number | undefined = undefined;
  static seen = 0;
  static {
    this.seen = 4;
  }
}
class R {
  toString(radix?: number): string {
    return "r" + String(radix);
  }
}
class Q {
  text(): string {
    return "s7";
  }
  toString(radix: number): string {
    return "r" + String(radix);
  }
}
class T {
  a = 6;
  b = this.a + 1;
  read = (): number => this.a * this.b;
  self(): this {
    return this;
  }
}
function main(): string {
  const w = new Sink();
  pour(w);
  const first = w.v;
  w.w = 3;
  const i: I = new Both();
  const t = new T();
  return (
    `${first} ${w.v} ${i.a} ${i.b}|${S.x}|` +
    `${new R()} ${new Q().text()} ${new Q().toString(16)}|` +
    `${t.read()} ${t.b} ${t.self() === t}|${S.seen}`
  );
}
