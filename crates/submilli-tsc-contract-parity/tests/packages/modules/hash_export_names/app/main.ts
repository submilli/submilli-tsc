// result: 1 f 1 20 C.prototype.m 5 C#m 1 10 1,2 6 9 7 2 3 2 v 4 id mine mine 8 star star
import {
  C,
  a,
  write,
  asserted,
  "C#static#s" as f,
  "C#static#count" as count,
  "C#m" as method,
  "a#<closure>" as g,
  "x#y" as written,
  "x%23y" as escaped,
  "K#L" as Box,
  "E#F" as Level,
  "#assert" as mine,
  "#" as hash,
  "s#t" as starred,
} from "@t/lib";
import type { "I#J" as Point, "A#B" as Id } from "@t/lib";

function main(): string {
  const c = new C();
  const one = a;
  const twice = g;
  const before = written;
  write(9);
  const p: Point = { x: 2 };
  const boxes = [Box.of(3), new Box<number>(4)];
  const box = new Box<string>("v");
  const level: Level = Level.High;
  const id: Id = "id";
  const held = mine;
  return [
    `${C.s()} ${f()} ${C.count} ${count()} ${c.m()} ${c.size} ${method()}`,
    `${one()} ${twice(5)} ${[1].map((n) => `${n},${g(n)}`).join()}`,
    `${before} ${written} ${escaped} ${p.x} ${boxes[0]!.value} ${Box.made - 1} ${box.value}`,
    `${level} ${id} ${mine(true)} ${held(true)} ${asserted()} ${hash()} ${starred()}`,
  ].join(" ");
}
