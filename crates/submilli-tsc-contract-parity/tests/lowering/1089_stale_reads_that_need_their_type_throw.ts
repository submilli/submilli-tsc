// result: 0
// A use that needs the narrowed type of a value another function or a
// write changed after the test throws a `TypeError` that the program
// catches (PRF-034, rows `narrowing-across-calls` and
// `path-narrowing-across-calls`): of a variable, a property, a private
// field, a static, a key of one or several names and a member of a narrowed
// `this`. Where JavaScript goes on with the value (`"undefined"` of a
// number's `length`), the throw is the operator's decision (O-127, O-136,
// D-1015): never a wrong value.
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
let g: string | number = "a";
function setG(): void {
  g = 5;
}
function text(value: string): string {
  return value.toUpperCase();
}
interface Box {
  v: string | number;
}
function set(b: Box): void {
  b.v = 5;
}
class Held {
  #v: string | number = "a";
  static s: string | number = "a";
  static a: string | number = "a";
  static b: string | number = "a";
  p: string | number = "a";
  q: string | number = "a";
  set(): void {
    this.#v = 5;
    Held.s = 5;
    Held.a = 5;
    this.p = 5;
  }
  own(): string {
    if (typeof this.#v === "string") {
      this.set();
      return this.#v.toUpperCase();
    }
    return "no";
  }
  narrowed(): string {
    if (this instanceof Sub && typeof this.p === "string") {
      this.set();
      return this.p.toUpperCase();
    }
    return "no";
  }
  static read(): string {
    if (typeof this.s === "string") {
      new Held().set();
      return this.s.toUpperCase();
    }
    return "no";
  }
}
class Sub extends Held {
  z = 1;
}
function main(): number {
  thrown(() => {
    g = "a";
    if (typeof g === "string") {
      setG();
      return g.length;
    }
    return 0;
  }, 1);
  thrown(() => {
    g = "a";
    setG();
    return text(g);
  }, 2);
  thrown(() => {
    let r: string | number = "a";
    const change = (): void => {
      r = 1;
    };
    if (typeof r === "string") {
      change();
      return r.toUpperCase();
    }
    return 0;
  }, 3);
  thrown(() => {
    const b: Box = { v: "a" };
    if (typeof b.v === "string") {
      set(b);
      return b.v.toUpperCase();
    }
    return 0;
  }, 4);
  thrown(() => {
    const b: Box = { v: "a" };
    const other: Box = b;
    if (typeof b.v === "string") {
      other.v = 5;
      return b["v"].toUpperCase();
    }
    return 0;
  }, 5);
  thrown(() => new Held().own(), 6);
  thrown(() => new Sub().narrowed(), 7);
  thrown(() => {
    Held.s = "a";
    return Held.read();
  }, 8);
  thrown(() => {
    Held.s = "a";
    if (typeof Held.s === "string") {
      new Held().set();
      return Held.s.toUpperCase();
    }
    return 0;
  }, 9);
  thrown(() => {
    const read = (key: "a" | "b"): string => {
      Held.a = "a";
      if (typeof Held[key] === "string") {
        new Held().set();
        return Held[key].toUpperCase();
      }
      return "no";
    };
    return read("a");
  }, 10);
  thrown(() => {
    const read = (held: Held, key: "p" | "q"): string => {
      if (typeof held[key] === "string") {
        held.set();
        return held[key].toUpperCase();
      }
      return "no";
    };
    return read(new Held(), "p");
  }, 11);
  thrown(() => {
    const r: Record<string, string | number> = { k: "a" };
    const change = (): void => {
      r["k"] = 5;
    };
    const read = (key: string): string => {
      if (typeof r[key] === "string") {
        change();
        return r[key].toUpperCase();
      }
      return "no";
    };
    return read("k");
  }, 12);
  thrown(() => {
    const b: { v?: string } = { v: "a" };
    if (b.v !== undefined) {
      delete b["v"];
      return b.v.toUpperCase();
    }
    return 0;
  }, 13);
  thrown(() => {
    const b: { v?: { n: number } } = { v: { n: 1 } };
    const clear = (): void => {
      b.v = undefined;
    };
    if (b.v) {
      clear();
      // (TypeScript types `b.v?.n` as `b.v.n`: JavaScript gives
      // `undefined`.)
      return b.v?.n;
    }
    return 0;
  }, 14);
  thrown(() => {
    // (The right operand, a number, where the type is `string`.)
    let s: string | null = "abc";
    const clear = (): void => {
      s = null;
    };
    if (s !== null) {
      clear();
      const t = s ?? 55;
      return t.length;
    }
    return 0;
  }, 15);
  return failed;
}
