// result: ok
import { Base, Counter, Settings, SubCounter, Unwidened, readSub } from "@test/lib";

class SubSettings extends Settings {}
class Local extends Counter {}
class GrandSub extends SubCounter {}

// (Each static is read by a function: an assertion of `Local.count === 5`
// would hold until `Local.count` is written, and `Counter.count` is another.)
function levels(): string {
  return `${Settings.level} ${SubSettings.level}`;
}

function counts(): string {
  return `${Counter.read()} ${Local.count} ${SubCounter.count} ${readSub()} ${GrandSub.count}`;
}

function main(): string {
  assert(levels() === "1 1", levels());
  Settings.setNamed("abc");
  assert(levels() === "3 3", levels());
  Settings.level = 10;
  assert(levels() === "10 10", levels());
  assert(Settings.level++ === 10 && levels() === "11 11", levels());

  assert(Base.t === "bt", Base.t);
  Base.setShown("next");
  Base.t += "!";
  assert(Base.t === "next!", Base.t);
  const xs: number[] = [42];
  Unwidened.count = xs[0];
  assert(Unwidened.count === 42);

  Counter.count = 5;
  assert(counts() === "5 5 5 5 5", counts());
  Counter.count += 2;
  assert(counts() === "7 7 7 7 7", counts());
  Local.count = 9;
  assert(counts() === "7 9 7 7 7", counts());
  SubCounter.count = 42;
  assert(counts() === "7 9 42 42 42", counts());
  const prev = GrandSub.count++;
  assert(prev === 42 && counts() === "7 9 42 42 43", counts());
  assert(Counter.LIMIT === 10 && Local.LIMIT === 10 && SubCounter.LIMIT === 10);
  return "ok";
}
