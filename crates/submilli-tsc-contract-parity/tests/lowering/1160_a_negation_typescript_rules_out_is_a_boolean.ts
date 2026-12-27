// result: 0
// A `!` TypeScript types `true` or `false` of a value that may be missing or
// stale (INT-161, I-921, I-923): the boolean it is, in the operators over it, the
// locals, the closures, the functions and the literals it goes to.
type User = { id: string; name: string };
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
const ann: User = { id: "a", name: "ann" };
const known: Record<string, User> = { a: ann };
function status(users: Record<string, User>, id: string): string {
  const isNew = id && !users[id];
  return isNew ? "new" : "known";
}
function closures(users: Record<string, User>, id: string): string {
  const before = () => (isNew ? "new" : "known");
  const isNew = id && !users[id];
  const after = () => (isNew ? "new" : "known");
  return before() + after() + typeof isNew;
}
// (Passed on and given back: by functions called by their names alone, by one
// passed as a value, and to places the program types.)
function say(on: false | string): string {
  return on ? "new" : "known";
}
function isNewUser(users: Record<string, User>, id: string) {
  return id && !users[id];
}
function wrap(users: Record<string, User>, id: string): false | string {
  return !users[id] && id + "!";
}
class Note {
  on: false | string = false;
  constructor(readonly first: false | string) {}
  put(on: false | string): string {
    this.on = on;
    return this.on ? "on" : "off";
  }
}
function first<T>(a: T, b: T): T {
  return a ?? b;
}
function pair<T>(a: T, b: T): T[] {
  return [a, b];
}
function places(users: Record<string, User>, id: string): string {
  const isNew = id && !users[id];
  const note = new Note(!users[id]);
  const held = { on: !users[id], list: [!users[id]] };
  const map = new Map([["k", !users[id]]]);
  const run = (on: false | string) => (on ? "1" : "0");
  const given = isNewUser(users, id);
  return [
    say(isNew),
    say(!users[id]),
    given ? "1" : "0",
    String(wrap(users, id)),
    note.put(!users[id]),
    note.first ? "1" : "0",
    held.on ? "1" : "0",
    held.list[0] ? "1" : "0",
    map.get("k") ? "1" : "0",
    [!users[id]].map((on) => (on ? "1" : "0")).join(""),
    run(!users[id]),
    String(first(isNew, isNew)),
    String(pair(isNew, !users[id]).length),
    ((on: false | string = !users[id]) => (on ? "1" : "0"))(),
  ].join(" ");
}
// (I-921's other forms.)
function forms(items: User[], hits: User[], seen: Record<string, boolean>, c: boolean, n: number, name: string): string {
  const item = items[0];
  const hit = hits[0] ?? null;
  const v1 = c ? n : !item;
  const v2 = c ? n : !!item;
  const v3 = c ? n : !hit;
  const v4 = !c && !seen[name] && name;
  let v5 = !item && name;
  v5 = !hit && name;
  return [v1, v1 || 5, v2, v2 || 5, v3, v3 || 5, v4, v4 || 5, v5, v1 ? "y" : "n", v3 ? "y" : "n"].map((v) => String(v)).join(" ");
}
// (I-923: past a test of such a local, which leaves TypeScript `never`.)
function past(items: User[], ready: boolean, spare: number): string {
  const only = (items[0] as { name: string }) && !items[1];
  if (!only) {
    return "off";
  }
  const kept = ready ? only : 5;
  let late;
  late = only || 5;
  const texts = [
    String(kept),
    String(spare || only),
    String(spare && only),
    String(only || 5),
    String(only ?? 5),
    String(only && 5),
    String(late),
    String({ q: only || 5 }.q),
    String([only && spare][0]),
    String(first(only || 5, only ?? 5)),
    String(`a${only ? only : "no"}`),
    String("a" + (only ? only : null)),
    String((only || 5) === 5),
    String(typeof (ready ? only : "no")),
  ];
  const text = only ? only : "no";
  const show = () => String(value && ready);
  const value = only || items[0];
  return texts.join(" ") + (text ? " y" : " n") + show();
}
// (A value a call made stale.)
function stale(tick: (flag: { on: boolean }) => void, user: User | null): string {
  const flag = { on: false };
  if (flag.on) {
    return "on";
  }
  tick(flag);
  const off = !flag.on && user;
  const who = !flag.on || user;
  return [String(off), String(flag.on || "w"), String(who && 1), String(who === true), String(!!flag.on)].join(" ");
}
function main(): number {
  check(status({}, "a"), "new", 1);
  check(status(known, "a"), "known", 2);
  check(status({}, ""), "known", 3);
  check(closures({}, "a"), "newnewboolean", 4);
  check(closures(known, "a"), "knownknownboolean", 5);
  check(closures({}, ""), "knownknownstring", 6);
  check(places({}, "a"), "new new 1 a! on 1 1 1 1 1 1 true 2 1", 7);
  check(places(known, "a"), "known known 0 false off 0 0 0 0 0 0 false 2 0", 8);
  check(forms([], [], {}, false, 3, "z"), "true true false 5 true true z z z y y", 9);
  check(forms([ann], [ann], { z: true }, false, 3, "z"), "false 5 true true false 5 false 5 false n n", 10);
  check(forms([], [], {}, true, 3, "z"), "3 3 3 3 3 3 false 5 z y y", 11);
  check(past([ann], true, 0), "true true 0 true true 5 true true 0 true atrue atrue false boolean ytrue", 12);
  check(past([ann], false, 3), "5 3 true true true 5 true true 3 true atrue atrue false string yfalse", 13);
  check(past([ann, ann], true, 0), "off", 14);
  check(stale(() => {}, ann), "[object Object] w 1 true false", 15);
  check(stale((flag) => { flag.on = true; }, ann), "false true 1 false true", 16);
  check(stale((flag) => { flag.on = true; }, null), "false true null false true", 17);
  return failed;
}
