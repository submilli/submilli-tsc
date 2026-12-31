// result: 0
// A value whose type names a type parameter, on the right of an operator whose
// left side always holds to TypeScript (INT-467, I-3206), given to a place outside
// the generic function: a parameter, a variable, a member, each read there. With
// the operator beside it that made the first program an internal failure, and with
// a left side that no longer holds, so that the place holds the value.
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function chk(c: boolean): string {
  return typeof c + (c ? "+" : "-") + String(c);
}
function spread<T>(items: T[], names: string[], ok: true): string {
  const all = names ?? [...items];
  return chk(ok || [...[items]]) + all.join();
}
function beside(state: "open" | "closed", verbose: boolean): string {
  const quiet = state || (verbose && `unknown ${state}`);
  return String(quiet);
}
let kept: boolean = false;
class Flag {
  static all: true = true;
  on: true = true;
  text(): string {
    return typeof this.on + String(this.on && 5) + String(this.on || 6);
  }
  take(c: true): string {
    return typeof c + String(c && 5);
  }
}
const arrow = (c: boolean, d: boolean): string => typeof c + typeof d;
const listed: boolean[] = [];
function rest(...all: boolean[]): string {
  return all.map((one) => typeof one).join();
}
function same<V>(value: V): V {
  return value;
}
function passed(c: boolean): string {
  const again = c;
  return chk(again) + String(Array.isArray(again));
}
function stale<T>(items: T[], one: T, flag: Flag): string {
  let done = false;
  const finish = () => {
    done = true;
  };
  finish();
  kept = !done || [...items];
  flag.on = !done || [...items];
  Flag.all = !done || [...[items]];
  listed.push(!done || [...items]);
  function give(): boolean {
    let ended = false;
    const end = () => {
      ended = true;
    };
    end();
    return !ended || [...items];
  }
  const own: boolean = !done || [...items, one];
  return [
    chk(!done || [...items]),
    chk(!done || one),
    chk(!done || { one }.one),
    passed(!done || [...items]),
    arrow(!done || [...items], !done || [one]),
    ((c: boolean) => typeof c)(!done || [...items]),
    rest(!done || [...items], !!done && [...items]),
    flag.take(!done || [...items]),
    typeof same(!done || [...items]),
    chk(give()),
    chk(own),
    chk(!!done && [...items]),
    chk(!done || (items.length > 9 && [...items])),
  ].join("|");
}
class Held<T> {
  constructor(readonly items: T[]) {}
  toString(): string {
    return "held";
  }
  say(): string {
    let done = false;
    [1].forEach(() => {
      done = true;
    });
    return chk(!done || [...this.items]) + chk(!done || this) + chk(!done || [this]);
  }
}
function outer<T>(items: T[]): string {
  let inside: boolean = false;
  function inner<U>(own: U[]): void {
    let done = false;
    const finish = () => {
      done = true;
    };
    finish();
    inside = !done || [...own, ...items];
  }
  inner(["u"]);
  return chk(inside);
}
function keyed<T, K extends keyof T>(value: T, key: K): string {
  let done = false;
  const finish = () => {
    done = true;
  };
  finish();
  return chk(!done || [value[key]]);
}
// (Values that name no type parameter, and places whose stated type has the value's:
// each keeps it, in a method of any class too.)
interface User {
  name: string;
}
function act(call: boolean | (() => string)): string {
  return typeof call === "function" ? call() : "none";
}
function told(call: boolean | (() => unknown)): string {
  return typeof call === "function" ? String(call()) : "none";
}
let noted: true | { n: unknown; s?: string } = true;
const place: { on: true; call: true | (() => string) } = { on: true, call: true };
class Repo {
  users: User[] = [{ name: "a" }];
  find(index: number): string {
    return act(!this.users[index] && (() => "missing " + index));
  }
  note(): void {
    let done = false;
    const finish = () => {
      done = true;
    };
    finish();
    noted = !done || { n: 1 };
    place.on = !done || { n: 1 };
    place.call = !done;
  }
}
function named<T>(one: T, items: T[]): string {
  let done = false;
  const finish = () => {
    done = true;
  };
  finish();
  noted = !done || { n: one };
  place.on = !done || [...items];
  place.call = !done;
  return told(!done || (() => one));
}
// (A function that names it in its predicate, or in its own type parameter, alone.)
function kind(c: boolean): string {
  return typeof c;
}
function guarded<T>(one: T, is: (x: unknown) => x is T): string {
  let done = false;
  const finish = () => {
    done = true;
  };
  finish();
  function given<U = T>(value?: U): number {
    return value === undefined ? 1 : 2;
  }
  kept = !done || is;
  return [
    typeof kept,
    passed(!done || { is }).slice(0, 7),
    kind(!done || is),
    kind(!done || given),
    kind(!done || (<U extends T>(value: U): number => 1)),
    kind(!done || [<U extends T>() => 1]),
    kind(!done || (<K extends keyof T>(key: K): string => typeof one[key])),
    kind(!done || is(one)),
  ].join("|");
}
function isNumber(value: unknown): value is number {
  return typeof value === "number";
}
function readNoted(): string {
  if (noted !== true) {
    noted.s = "q";
    return noted.s + String(noted.n);
  }
  return "no";
}
function readCall(): string {
  const call = place.call;
  return typeof call === "function" ? call() : String(call);
}
function main(): number {
  check(spread([1], ["a", "b"], true), "boolean+truea,b", 1);
  check(beside("open", true), "open", 2);
  const flag = new Flag();
  check(
    stale([1, 2], 3, flag),
    [
      "object+1,2",
      "number+3",
      "number+3",
      "object+1,2true",
      "objectobject",
      "object",
      "object,object",
      "object5",
      "object",
      "object+1,2",
      "object+1,2,3",
      "object+1,2",
      "boolean-false",
    ].join("|"),
    3,
  );
  check(chk(kept), "object+1,2", 4);
  check(flag.text(), "object51,2", 5);
  check(typeof Flag.all + String(Flag.all && 5), "object5", 6);
  check(chk(listed[0]), "object+1,2", 7);
  check(stale(["a"], "b", flag).startsWith("object+a|string+b|string+b|"), true, 8);
  check(new Held([1, 2]).say(), "object+1,2object+heldobject+held", 9);
  check(outer([1]), "object+u,1", 10);
  check(keyed({ a: 7 }, "a"), "object+7", 11);
  const repo = new Repo();
  check(repo.find(3) + repo.find(0), "missing 3none", 12);
  repo.note();
  check(readNoted() + readCall(), "q1false", 13);
  check(named(7, [7]), "7", 14);
  check(readNoted() + readCall(), "q7false", 15);
  check(
    guarded(7, isNumber),
    "function|object+|function|function|function|object|function|boolean",
    16,
  );
  return failed;
}
