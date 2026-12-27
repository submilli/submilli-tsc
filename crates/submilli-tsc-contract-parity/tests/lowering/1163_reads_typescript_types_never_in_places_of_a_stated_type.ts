// result: 0
// A read TypeScript types `never`, past a test of a value it rules out by a `!`,
// where a function returns it, a parameter or a stated local takes it, or a
// conditional gives it: of every type to TypeScript, so its place keeps its stated
// type, and the value goes on through a method, a static method and a sum as what
// it is (INT-161, D-1046). Beside it, a `switch` after which code goes on, a call
// whose type argument is one, and operators, some with no `!` at all.
type User = { id: string };
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
const nobody: Record<string, User> = {};
const ann: User = { id: "ann" };
function label(users: Record<string, User>, id: string): string {
  const isNew = !users[id];
  if (isNew) {
    return isNew;
  }
  return "known";
}
function count(users: Record<string, User>, id: string): number {
  const isNew = !users[id];
  if (isNew) {
    return isNew;
  }
  return 5;
}
function names(users: Record<string, User>, id: string): string[] {
  const isNew = !users[id];
  return isNew ? isNew : ["known"];
}
function same(text: string): string {
  return text;
}
function stored(users: Record<string, User>, id: string): string {
  const isNew = !users[id];
  let text: string = "known";
  if (isNew) {
    const own: string = isNew;
    text = same(own);
  }
  return text;
}
class Cards {
  title(users: Record<string, User>): string {
    return label(users, "a");
  }
  size(users: Record<string, User>) {
    return count(users, "a");
  }
  all(users: Record<string, User>): string[] {
    return names(users, "a");
  }
  static title(users: Record<string, User>): string {
    return label(users, "a");
  }
  static stored(users: Record<string, User>): string {
    return stored(users, "a");
  }
}
function used(users: Record<string, User>): string {
  const cards = new Cards();
  return [
    typeof cards.title(users),
    typeof cards.size(users),
    typeof cards.all(users),
    typeof Cards.title(users),
    typeof Cards.stored(users),
    count(users, "a") + 1,
    count(users, "a") * 2,
    label(users, "a") ? "T" : "F",
  ].join(" ");
}
// A `switch` that falls out goes on.
function switched(users: Record<string, User>, id: string): string {
  let text = "new";
  switch (!users[id]) {
    case false:
      text = "known";
  }
  return text;
}
function identity<T>(value: T): T {
  return value;
}
function given(text: string): string {
  let found = false;
  [1].forEach(() => {
    found = true;
  });
  return identity(found && text) || "none";
}
// A stale read of a boolean, in an operator that goes to a place of its type or to
// a function with type parameters, whose result may hold one beside `undefined`.
function maybe<T>(value: T): T | undefined {
  return value;
}
function kind<T>(value?: T): string {
  return typeof value;
}
function first<T>(values: T[]): string {
  return typeof values[0];
}
class Kinds {
  static of(value: boolean): string {
    return typeof value;
  }
  static text(value: string): string {
    return typeof value;
  }
  static maybe<T>(value: T): T | undefined {
    return value;
  }
}
function stale(text: string, count: number): string {
  let found = false;
  [1].forEach(() => {
    found = true;
  });
  const either: string = (found && count) || text;
  return [
    maybe(found && text) ? "T" : "F",
    maybe(found && text) || "z",
    Kinds.maybe(found && text) ? "T" : "F",
    kind(found && text),
    first([found && text]),
    Kinds.of(found && text),
    Kinds.text((found && count) || text),
    Kinds.text(either),
  ].join(" ");
}
function negated(users: Record<string, User>, text: string): string {
  const both = maybe(!users["a"] && text);
  return (both ? "T" : "F") + String(both || "z") + String(!both);
}
// No `!`: a right operand that TypeScript leaves out, as an element is always there.
function plain(on: boolean, items: User[], other: boolean): string {
  const first = on || items[0] || other;
  const chosen = (other ? other : items[0]) || other;
  return String(first || "none") + String(first || null) + String(chosen || "z");
}
// Joined to a string.
function joined(n: number, items: User[]): string {
  const item = items[1];
  return "x" + (n || (!items[1] || (items[1] && ann))) + (n || (!item || (item && item)));
}
function several(users: Record<string, User>, other: User | null): string {
  let text = "x" + (!users["a"] || !users["b"] || users["b"]);
  text += (!!users["a"] && !!users["b"] && users["b"]);
  text += (!users["a"] || !users["b"] || users["a"]);
  text += ((other || !!users["b"]) && users["a"]);
  return text + ((!!users["b"] && other) && users["a"]);
}
// An operator TypeScript types `never`, where a parameter or a stated local takes it.
function size(value: number): string {
  return typeof value + String(value) + (value ? "T" : "F") + String(value + 1);
}
function operators(items: User[], n: number, on: boolean): string {
  const last = (items[0] as { id: string }) && !items[1];
  if (last) {
    const own: number = last || n;
    return [
      size(own),
      size(last ?? n),
      size(on ? last : last),
      size(last && last),
      size((last || last) ?? last),
      size(last && n),
    ].join(" ");
  }
  return "none";
}
function main(): number {
  check(used(nobody), "boolean boolean boolean boolean boolean 2 2 T", 1);
  check(used({ a: ann }), "string number object string string 6 10 T", 2);
  check(switched(nobody, "a"), "new", 3);
  check(switched({ a: ann }, "a"), "known", 4);
  check(given("q"), "q", 5);
  check(plain(false, [], false), "nonenullz", 6);
  check(plain(true, [], true), "truetruetrue", 7);
  check(joined(0, []), "xtruetrue", 8);
  check(joined(3, []), "x33", 9);
  check(stale("q", 3), "T q T string string string number number", 10);
  check(negated(nobody, "q"), "Tqfalse", 11);
  check(negated({ a: ann }, "q"), "Fztrue", 12);
  check(several(nobody, null), "xtruefalsetruefalsefalse", 13);
  check(several({ a: ann }, null), "xtruefalsetruefalsefalse", 14);
  check(several({ a: ann, b: ann }, null), "x[object Object][object Object][object Object][object Object]null", 15);
  const one = "booleantrueT2";
  check(operators([ann], 7, true), [one, one, one, one, one, "number7T8"].join(" "), 16);
  check(operators([ann, ann], 7, true), "none", 17);
  return failed;
}
