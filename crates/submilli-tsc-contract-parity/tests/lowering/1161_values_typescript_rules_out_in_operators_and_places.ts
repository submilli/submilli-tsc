// result: 0
// What an operator gives beside a `!` TypeScript types `true` or `false` of a
// value that may be missing (INT-161, D-1046): an object, a function or another
// primitive than the type of the place it goes to, taken there as it is, and by
// what reads it there. JavaScript throws a `TypeError` for one called or iterated
// that is no function and no array, and so does this.
type User = { id: string; run: () => string };
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function outcome(run: () => string): string {
  try {
    return run();
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "other";
  }
}
const ann: User = { id: "a", run: () => "ran" };
const spare: User[] = [ann];
// (TypeScript types `who` a `User`, `kept` a `number`, `text` a `string`.)
function operands(users: User[], n: number, s: string, use: number): string {
  const who = !users[0] || ann;
  const kept = (!users[0] && spare[0]) || n;
  const text = (!users[0] && ann) || s;
  const list = !users[0] || [n];
  switch (use) {
    case 0:
      return String(who.id);
    case 1:
      return JSON.stringify({ ...who, run: 1 });
    case 2:
      return who.run();
    case 3:
      return String(kept * 2) + String(kept > 1) + String(-kept);
    case 4:
      return String(kept + 1);
    case 5:
      return String(text);
    case 6:
      return JSON.stringify([...list]);
    case 7: {
      let total = 0;
      for (const item of list) {
        total += item;
      }
      return String(total);
    }
    default:
      return String((!users[0] || ann)?.id);
  }
}
// (A missing right operand TypeScript leaves out, stored as it is.)
function missing(users: User[], others: User[], s: string): string {
  const last = (users[0] as { id: string }) && !users[1];
  const kept = (last && 5) ?? (last && last);
  const off = !ann && others[0];
  return [String(kept), String(last ?? s), String(off), typeof last].join(" ");
}
// (Functions called by name alone, on from one to the next.)
function outer(on: false | string) {
  return inner(on) || 7;
}
function inner(on: false | string, alt = on && "alt") {
  return on && alt;
}
function calls(users: User[], s: string): string {
  const on = !users[0] && s;
  const said = ((held = on || !users[0]) => `${held}`)();
  return [String(outer(on)), String(outer(!users[0])), said].join(" ");
}
// (Members of what is passed as a whole, and the library's inputs.)
class Box<T> {
  constructor(readonly value: T) {}
  get(): T {
    return this.value;
  }
}
function held(users: User[], s: string): string {
  const flag = !users[0] && ann;
  const box = new Box(flag);
  const set = new Set([flag, !users[0]]);
  const row: { flag: false; list: false[] } = { flag: !users[0], list: [!users[0]] };
  row.list.push(!users[0]);
  const { flag: read } = row;
  const get = (): false => !users[0];
  return [
    typeof box.get(),
    String(set.size),
    String(row.list.length) + String(row.list.includes(!users[0])),
    read ? "1" : "0",
    get() ? "1" : "0",
    row.flag || s,
    String(s.length > 0 && !users[0]).slice(0, 2),
  ].join(" ");
}
// (A `{}` and a `number` may be falsy, which TypeScript's type of an `&&` leaves
// out: row `and-falsy-operand`.)
function falsy(users: Record<string, User>, some: {}, count: number, ready: boolean): string {
  const first = (!users["z"] && some) && !ready;
  const second = (!users["z"] && count) && "text";
  return String(first) + " " + String(second);
}
// (An object of an element that may be missing, taken as another kind: by a
// function called by its name, a static method, a call's type argument.)
function twice(count: number): number {
  return count * 2;
}
function isMany(count: number): boolean {
  return (count ?? 1) > 1;
}
function same<T>(value: T): T {
  return value;
}
class Names {
  static of(user: false | User): unknown {
    return user ? user.id : "none";
  }
}
function followed(users: User[], tasks: (() => string)[], count: number): string {
  const none: Record<string, User> = {};
  const who: User | null = !none["z"] || users[0];
  return [
    twice((!none["z"] && users[0]) || count),
    isMany((!none["z"] && users[0]) || count),
    Names.of((!none["z"] && tasks[0]) || !none["z"]),
    (who ?? spare[0]).id,
    same((!none["z"] && users[0]) || count) * 1,
  ].map(String).join(" ");
}
function main(): number {
  const some = [ann];
  const empty = ["undefined", '{"run":1}', "TypeError", "NaNfalseNaN", "[object Object]1", "[object Object]", "TypeError", "TypeError", "undefined"];
  const full = ["a", '{"id":"a","run":1}', "ran", "6true-3", "4", "s", "[3]", "3", "a"];
  for (let use = 0; use < 9; use += 1) {
    check(outcome(() => operands([], 3, "s", use)), empty[use], 1 + use);
    check(outcome(() => operands(some, 3, "s", use)), full[use], 11 + use);
  }
  check(missing([], [], "s"), "undefined s false undefined", 21);
  check(missing(some, [], "s"), "5 true false boolean", 22);
  check(missing([ann, ann], some, "s"), "false false false boolean", 23);
  check(calls([], "s"), "alt alt s", 24);
  check(calls(some, "s"), "7 7 false", 25);
  check(held([], "s"), "object 2 2true 1 1 true tr", 26);
  check(held(some, "s"), "boolean 1 2true 0 0 s fa", 27);
  check(falsy({}, 0, NaN, false), "0 NaN", 28);
  check(falsy({}, "a", 1, false), "true text", 29);
  check(followed([], [], 3), "6 true undefined undefined 3", 30);
  check(followed(some, [() => "task"], 3), "NaN false undefined undefined NaN", 31);
  return failed;
}
