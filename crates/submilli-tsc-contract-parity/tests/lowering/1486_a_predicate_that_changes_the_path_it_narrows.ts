// result: 0
// A predicate's or an assertion's call that stores a value of another type
// in the path it narrows (row `stable-predicate-reference`, O-37 as amended,
// PRF-411): the read past it is checked again, so a use that needs the type
// throws a `TypeError`, one that takes any value has the value that is
// there, and no value is taken for another's. One check for each kind of
// type the check tells. JavaScript, which has no check, gives a value for the
// uses of `unchecked`; each throws here, as past any other call (row
// `path-narrowing-across-calls`, D-1021).
type Point = { x: number; y: number };
type Name = { first: string };
type Texts = { kind: "texts"; list: string[] };
type Counts = { kind: "counts"; list: number[] };
type Value =
  | string
  | number
  | boolean
  | null
  | undefined
  | bigint
  | number[]
  | Point
  | Name
  | Texts
  | Counts
  | Map<string, number>
  | Set<string>
  | RegExp
  | Uint8Array;
type Box = { v: Value };
class Cell {
  held = "a";
}
type Json = Record<string, unknown>;
let change: () => void = () => {};
function isText(x: Value): x is string {
  change();
  return typeof x === "string";
}
function isNum(x: Value): x is number {
  change();
  return typeof x === "number";
}
function isBig(x: Value): x is bigint {
  change();
  return typeof x === "bigint";
}
function isList(x: Value): x is number[] {
  change();
  return Array.isArray(x);
}
function isMap(x: Value): x is Map<string, number> {
  change();
  return x instanceof Map;
}
function isSet(x: Value): x is Set<string> {
  change();
  return x instanceof Set;
}
function isPattern(x: Value): x is RegExp {
  change();
  return x instanceof RegExp;
}
function isBytes(x: Value): x is Uint8Array {
  change();
  return x instanceof Uint8Array;
}
function isTexts(x: Value): x is Texts {
  change();
  return typeof x === "object" && x !== null && "kind" in x && x.kind === "texts";
}
function isPoint(x: Value): x is Point {
  change();
  return typeof x === "object" && x !== null && "x" in x;
}
function isObj(x: unknown): x is Json {
  change();
  return typeof x === "object" && x !== null && !Array.isArray(x);
}
function assert(c: boolean): asserts c {
  if (!c) {
    throw new Error("assertion");
  }
  change();
}
function takesText(x: string): string {
  const texts: string[] = [x];
  return texts.join() + x.slice(0, 1);
}
function takesNumber(x: number): number {
  return Math.max(x, 1) + x * 2;
}
let failed = 0;
// Counts a check whose use gives a value, or throws anything but a
// `TypeError`.
function throws(name: string, use: () => unknown): void {
  try {
    const value = use();
    console.log(name, "gave", String(value));
    failed++;
  } catch (error) {
    if (!(error instanceof TypeError)) {
      console.log(name, String(error));
      failed++;
    }
  }
}
// A use that JavaScript gives a value for, and that throws here.
function unchecked(name: string, use: () => unknown): void {
  throws(name, use);
}
function gives(name: string, value: unknown, expected: unknown): void {
  if (value !== expected) {
    console.log(name, "gave", String(value));
    failed++;
  }
}
function box(first: Value, second: Value): Box {
  const o: Box = { v: first };
  change = () => {
    o.v = second;
  };
  return o;
}
function main(): string {
  const point: Point = { x: 1, y: 2 };
  throws("a string, a number", () => {
    const o = box("a", 5);
    return isText(o.v) ? o.v.toUpperCase() : "no";
  });
  throws("a string, null", () => {
    const o = box("a", null);
    return isText(o.v) ? o.v.length : "no";
  });
  throws("a string, undefined", () => {
    const o = box("a", undefined);
    return isText(o.v) ? takesText(o.v) : "no";
  });
  throws("a string, a boolean", () => {
    const o = box("a", true);
    return isText(o.v) ? o.v.trim() : "no";
  });
  throws("a string, an object", () => {
    const o = box("a", point);
    return isText(o.v) ? takesText(o.v) : "no";
  });
  unchecked("a number, a string", () => {
    const o = box(1, "b");
    return isNum(o.v) ? takesNumber(o.v) : "no";
  });
  throws("a number, an array", () => {
    const o = box(1, [1]);
    return isNum(o.v) ? o.v.toFixed(1) : "no";
  });
  throws("a bigint, a number", () => {
    const o = box(1n, 2);
    return isBig(o.v) ? o.v + 1n : "no";
  });
  throws("a class's instance, a string", () => {
    const o: { v: Cell | string } = { v: new Cell() };
    change = () => {
      o.v = "b";
    };
    assert(o.v instanceof Cell);
    return o.v.held.length;
  });
  throws("a class's instance, an array", () => {
    const o: { v: Cell | string[] } = { v: new Cell() };
    change = () => {
      o.v = ["b"];
    };
    assert(o.v instanceof Cell);
    return o.v.held.length;
  });
  throws("a function, a string", () => {
    const o: { v: (() => number) | string } = { v: () => 1 };
    change = () => {
      o.v = "b";
    };
    assert(typeof o.v === "function");
    return o.v();
  });
  throws("a function, an object", () => {
    const o: { v: (() => number) | Point } = { v: () => 1 };
    change = () => {
      o.v = point;
    };
    assert(typeof o.v === "function");
    return o.v();
  });
  throws("a tuple, a number", () => {
    const o: { v: [string, number] | number } = { v: ["a", 1] };
    change = () => {
      o.v = 2;
    };
    assert(typeof o.v !== "number");
    return o.v[0].toUpperCase();
  });
  throws("an array, a map", () => {
    const o = box([1], new Map([["a", 1]]));
    return isList(o.v) ? o.v.map((x) => x + 1) : "no";
  });
  throws("an array, an object", () => {
    const o = box([1], point);
    return isList(o.v) ? o.v.push(2) : "no";
  });
  throws("an object, one of an array of other elements", () => {
    const o = box({ kind: "texts", list: ["a"] }, { kind: "counts", list: [1] });
    return isTexts(o.v) ? takesText(o.v.list[0]!) : "no";
  });
  throws("a map, a set", () => {
    const o = box(new Map([["a", 1]]), new Set(["a"]));
    return isMap(o.v) ? o.v.get("a") : "no";
  });
  throws("a set, an array", () => {
    const o = box(new Set(["a"]), [1]);
    return isSet(o.v) ? o.v.has("a") : "no";
  });
  throws("a regular expression, a string", () => {
    const o = box(/a/, "a");
    return isPattern(o.v) ? o.v.test("a") : "no";
  });
  throws("bytes, an object", () => {
    const o = box(new Uint8Array([1]), point);
    return isBytes(o.v) ? o.v.slice(0) : "no";
  });
  unchecked("an object, a string", () => {
    const o = box(point, "a");
    return isPoint(o.v) ? takesNumber(o.v.x) : "no";
  });
  throws("an object, null", () => {
    const o = box(point, null);
    return isPoint(o.v) ? o.v.x : "no";
  });
  unchecked("an object, one of another type", () => {
    const o = box(point, { first: "ada" });
    return isPoint(o.v) ? takesNumber(o.v.x) : "no";
  });
  throws("an assertion", () => {
    const o = box("a", 5);
    assert(typeof o.v === "string");
    return o.v.toUpperCase();
  });
  throws("a condition kept in a const", () => {
    const o = box("a", 5);
    const view: { readonly v: Value } = o;
    const ok = isText(view.v);
    return ok ? view.v.toUpperCase() : "no";
  });
  throws("a record's key", () => {
    const r: Json = { data: { name: "ada" } };
    change = () => {
      r["data"] = null;
    };
    return isObj(r["data"]) ? r["data"]["name"] : "no";
  });
  // A use that takes any value has the one that is there.
  const o = box("a", 5);
  gives("typeof", isText(o.v) ? typeof o.v : "no", "number");
  const p = box("a", null);
  gives("??", isText(p.v) ? (p.v ?? "none") : "no", "none");
  const q = box("a", 5);
  gives("===", isText(q.v) ? q.v === "a" : "no", false);
  const s = box(1, "b");
  gives("String", isNum(s.v) ? String(s.v) : "no", "b");
  const u: { v: string | undefined } = { v: undefined };
  change = () => {
    u.v = "b";
  };
  assert(u.v === undefined);
  gives("nothing, a string", u.v ?? "none", "b");
  const w: { v: boolean | string } = { v: false };
  change = () => {
    w.v = "b";
  };
  assert(typeof w.v === "boolean");
  gives("a boolean, a string", w.v ? "true" : "false", "true");
  const t = box("a", "c");
  gives("the same type", isText(t.v) ? t.v.toUpperCase() : "no", "C");
  return String(failed);
}
