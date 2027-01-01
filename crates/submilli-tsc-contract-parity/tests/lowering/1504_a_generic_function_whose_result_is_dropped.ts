// result: ok|aabbccddeeffgghhiijjkkll|kept:TTT
// A generic function where nothing but a dropped result decides its type
// parameter (I-4197, INT-604): TypeScript infers `void`, and JavaScript runs
// the function and drops what it gives, so its run-time tests of the type
// parameter take any value, as upstream's
// `generic_instantiation_dropped_result.ts`. Held at a type that returns
// `void`, and called in such a place. A `void` the program writes, or that an
// argument gives, is still tested (row `checked-as`; JavaScript tests no
// cast).
import session from "submilli:session";

interface G {
  <T>(v: unknown): T;
}
type F = (v: unknown) => void;
let log = "";
const id = <T,>(v: unknown): T => {
  log += String(v);
  const t = v as T;
  log += String(v);
  return t;
};
function dec<T>(v: unknown): T {
  return id<T>(v);
}
class C {
  m<T>(v: unknown): T {
    return id<T>(v);
  }
  static s<T>(v: unknown): T {
    return id<T>(v);
  }
}
const load = <T,>(key: string): T | undefined => session.get<T>(key);
function run(f: F, v: string): void {
  f(v);
}
function given<T>(f: (v: T) => void, v: unknown): T {
  f(v as T);
  return v as T;
}
function returned(v: string): void {
  return dec(v);
}
function throws(f: () => void): string {
  try {
    f();
    return "no";
  } catch {
    return "T";
  }
}
function generic<U>(v: U): void {
  const f: (v: U) => void = id;
  f(v);
}

function dropped(): string {
  const held: F = id;
  held("a");
  run(dec, "b");
  const o: { f: F } = { f: id };
  o.f("c");
  ["d"].forEach((v) => id(v));
  ["e"].forEach(id);
  returned("f");
  new C().m("g");
  ["h"].forEach((v) => new C().m(v));
  ["i"].forEach((v) => C.s(v));
  (id as F)("j");
  generic("k");
  const k: G = id;
  ["l"].forEach((v) => k(v));
  return log;
}
function kept(): string {
  log = "";
  const given1 = throws(() => id<void>("x"));
  const given2 = throws(() => {
    const f: F = id<void>;
    f("x");
  });
  const nothing: (v: void) => void = () => {};
  const given3 = throws(() => given(nothing, "x"));
  return given1 + given2 + given3;
}
function main(): string {
  session.set("str", "x");
  const ignore: (key: string) => void = load;
  ignore("str");
  ["str"].forEach((key) => session.get(key));
  return ["ok", dropped(), "kept:" + kept()].join("|");
}
