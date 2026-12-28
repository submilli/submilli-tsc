// result: 0
// The value an operator gives past a `!` that TypeScript has as `false`, though
// the element may be missing, at a place whose type is stated (row
// `stale-negation`, I-984, INT-148): a parameter, a result, a static field, an
// operator, the library's own parameter. Each takes the value as JavaScript does,
// with the element missing and present; what is called or iterated is JavaScript's
// `TypeError`.
type User = { id: string; go: () => string };
type Users = Record<string, User>;
let failures = 0;
function check(got: unknown, expected: string, what: string): void {
  if (String(got) !== expected) {
    console.log(what, String(got));
    failures++;
  }
}
const ann: User = { id: "ann", go: () => "went" };
const none: Users = {};
const some: Users = { z: ann };

class Log {
  static last = "";
  static size(text: string): string {
    return typeof text;
  }
  static many(count: false | number): unknown {
    return count || 9;
  }
  text(from: Users): string {
    return !from["z"] || "known";
  }
  sum(from: Users): number {
    return (!from["z"] && ann) || 5;
  }
}
function by(text: string): string {
  return "by " + text;
}
function names(from: Users): string[] {
  return !from["z"] || ["a"];
}
const isUser = <T extends User>(user: T): string => (user ? "T" : "F");
function last(from: Users, n: 1 | 2): number {
  switch (!from["z"] || n) {
    case 1:
      return 1;
    case 2:
      return 2;
  }
}
function run(g: () => string): string {
  return g();
}

function parameters(from: Users): string {
  const text = (!from["z"] && ann) || "s";
  return [Log.size(text), by(text), String(Log.many(!from["z"])), isUser(!!from["z"] && ann)].join(" ");
}
function results(from: Users): string {
  const log = new Log();
  return [String(names(from)), typeof log.text(from), typeof log.sum(from), String(last(from, 1))].join(" ");
}
function staticField(from: Users): string {
  Log.last = (!from["z"] && ann) || "s";
  return typeof Log.last;
}
function operators(from: Users, n: number): string {
  const w = (!from["z"] && ann) || n;
  const v = (!from["z"] && ann) || "s";
  let o = "by ";
  o += v;
  return [String(w * 2), String(w < 2), String(w + 1), "x" + (!from["z"] && ann), v + "q", o].join(" ");
}
function wide(from: Users, b: boolean): string {
  return String((!from["z"] || b) + ((!from["z"] && ["a"]) || "s"));
}
function library(from: Users, n: number): string {
  const only = !from["z"];
  return ["abc".slice(only || n), ["a", "b"].join(only || "c"), String(Math.abs(only || -3)), "abc".slice(only || undefined), String(Math.max(0, only || n))].join(" ");
}
function places(from: Users): string {
  const found = new Map<string, false>([["a", !from["z"] && ann]]);
  const g = (): false => !from["z"] && ann;
  const o = { who: !!from["z"] && ann };
  return [typeof (found.get("a") || "guest"), typeof (g() || 8), typeof (o.who || "guest")].join(" ");
}
type Named = { id: string; n: number };
class Box {
  id = "box";
}
function named(from: Users, own: Named): Named {
  return !from["z"] || own;
}
function boxed(from: Users, own: Box | null): Box | null {
  return !from["z"] || own;
}
function receivers(from: Users): string {
  const own: Named = { id: "own", n: 1 };
  const counts: Record<string, number> = { a: 1 };
  const read = [named(from, own).id, String(named(from, own)?.n), String(boxed(from, new Box())?.id)];
  named(from, own).id = "written";
  named(from, own).n += 2;
  named(from, own).n++;
  ((!from["z"] && ann) || counts).b = 5;
  ((!from["z"] && ann) || counts).a += 5;
  return [...read, own.id, String(own.n), JSON.stringify(counts), String(((!from["z"] && ann) || counts).a)].join(" ");
}
function keys(from: Users, key: string): string {
  const counts: Record<string, number> = { a: 1, true: 2 };
  const own = !from["z"] || key;
  const at = !from["z"] || 1;
  const either: string | number = key === "a" ? 1 : key;
  const list = [5, 6];
  return [String(at in list), String(((!from["z"] && "a") || 4) in counts), String((!from["z"] || either) in list), String(own in counts), String((!from["z"] || "b") in counts), String(((!from["z"] && ann) || "a") in counts)].join(" ");
}
function kind(use: () => unknown): string {
  try {
    return String(use());
  } catch (e) {
    return e instanceof TypeError ? "TypeError" : "other";
  }
}
function depth(from: Users, levels: number): number {
  return [1, [2, [3, [4]]]].flat(!from["z"] || levels).length;
}
function usedByKind(from: Users, h: () => string, ns: number[]): string {
  const call = !from["z"] || h;
  const list = !from["z"] || ns;
  const text = !from["z"] || "abc";
  const counts: Record<string, number> = { a: 1 };
  const held = !from["z"] || counts;
  return [
    kind(() => run(call)),
    kind(() => [1].map(call)),
    kind(() => [...list].length),
    kind(() => Math.max(...list)),
    kind(() => {
      let sum = 0;
      for (const n of list) sum += n;
      return sum;
    }),
    kind(() => text.toUpperCase()),
    kind(() => {
      const [first] = text;
      return first;
    }),
    kind(() => RegExp.escape(text)),
    kind(() => held.a++),
    kind(() => ((!from["z"] || counts).a += 2)),
    kind(() => typeof call),
  ].join(" ");
}

function main(): number {
  check([parameters(none), parameters(some)], "object by [object Object] true F,string by s 9 T", "parameters");
  check([results(none), results(some)], "true boolean object undefined,a string number 1", "results");
  check([staticField(none), staticField(some)], "object,string", "a static field");
  check(operators(none, 1), "NaN false [object Object]1 x[object Object] [object Object]q by [object Object]", "operators");
  check(operators(some, 1), "2 true 2 xfalse sq by s", "operators, present");
  check([wide(none, true), wide(some, true)], "truea,trues", "a `+` of two");
  check([library(none, 2), library(some, 2)], "bc atrueb 1 bc 1,c acb 3 abc 2", "the library's");
  check([places(none), places(some)], "object object string,string number object", "a default beside one");
  check(kind(() => receivers(none)), "TypeError", "receivers");
  check(receivers(some), 'own 1 box written 4 {"a":6,"b":5} 6', "receivers, present");
  check([keys(none, "a"), keys(some, "a")], "false true false true true false,true false true true false true", "the left operand of `in`");
  check([depth(none, 2), depth(some, 2)], "3,4", "a depth, a type parameter bounded by `number`");
  check(usedByKind(none, () => "h", [1, 2]), "TypeError TypeError TypeError TypeError TypeError TypeError TypeError TypeError TypeError TypeError boolean", "used by its kind");
  check(usedByKind(some, () => "h", [1, 2]), "h h 2 2 3 ABC a \\x61bc 1 4 function", "used by its kind, present");
  return failures;
}
