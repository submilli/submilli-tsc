// result: 0
// Where a value TypeScript rules out by a `!` goes to a place the back end lays
// out by its type, or tells the truth of by it (INT-161, D-1046): a stated result,
// a static method's parameter, a string, a `switch`, an assertion. Never the truth
// of an object nor a trap; where ours throws is `tests/ruled_out.rs`.
type User = { id: string };
type Holder = { cur: Runner | null };
type Runner = { id: string; go: () => string };
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
const users: Record<string, User> = {};
const ann: User = { id: "ann" };
// A stated result, of a function called by its name and of a static method, and a
// parameter of one with type parameters.
function found(id: string): User {
  return !!users[id] && ann;
}
class Users {
  static size(count: false | number): string {
    return count ? "some" : "none";
  }
}
function truth(user: User): string {
  return user ? "yes" : "no";
}
function stated(id: string): string {
  const user = found(id);
  return [
    found(id) ? "yes" : "no",
    user ? "yes" : "no",
    String(!user),
    String(user || "none"),
    truth(!!users[id] && ann),
    Users.size(!users[id]),
  ].join(" ");
}
// A template, and a string joined to it, of an object beside a boolean.
function joined(state: Holder, id: string, list: string[]): string {
  const none = !!users[id] && ann;
  let text = "t";
  text += !!users[id] || !list[0];
  return "s" + (state.cur || !state.cur) + (state.cur ?? !state.cur) + " " + none + " " + text;
}
// Operators that TypeScript types `never`, whose truth alone is taken, and of
// `true` and `false` beside a number.
function never(items: User[], ready: boolean, bit: 0 | 1): string {
  const out: string[] = [];
  if ((ready || items[1]) || ((ready || items[1]) ?? 4)) {
    out.push("one");
  }
  out.push(bit || (bit ?? false) ? "two" : "none");
  void (ready ? items[0] : !!users["z"]);
  return out.join(" ");
}
// A `switch` of one, and one under an assertion.
function switched(id: string, name: string): string {
  const isNew = !users[id];
  let out = "";
  switch (isNew) {
    case false:
      out += "old";
  }
  if (isNew) {
    switch (isNew) {
      case isNew:
        out += "case";
    }
  }
  const given = (isNew && name)!;
  return out + " " + ((isNew && name) as false ? "T" : "F") + " " + (given || "z");
}
// A member, an element and an argument of a rest parameter keep it whole.
function count(...values: (false | string)[]): string {
  return String(values.length) + (values[0] || "none") + (values[0] ? "T" : "F");
}
function kept(id: string): string {
  const row: { isNew: "" | false } = { isNew: id === "" ? "" : !users[id] };
  const isNew = row.isNew;
  return count(!users[id]) + (isNew ? "new" : "old") + String(isNew || "or") + String(isNew && 5);
}
function main(): number {
  check(stated("a"), "no no true none no some", 1);
  check(joined({ cur: null }, "a", ["q"]), "struetrue false tfalse", 2);
  check(never([], true, 1), "one two", 3);
  check(never([ann, ann], false, 0), "one none", 4);
  check(switched("a", "n"), "case T n", 5);
  check(kept("a"), "1trueTnewtrue5", 6);
  users["a"] = { id: "a" };
  check(stated("a"), "yes yes false [object Object] yes none", 7);
  check(joined({ cur: null }, "a", ["q"]), "struetrue [object Object] ttrue", 8);
  check(switched("a", "n"), "old F z", 9);
  check(kept("a"), "1noneFoldorfalse", 10);
  check(kept(""), "1trueToldor", 11);
  return failed;
}
