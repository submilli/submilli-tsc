// result: aaaa 1 10 1 1 | rzrr 1 20 1 6 | z rrr | rzrm 101 20 7 7 | mrz 101 | on off on 3 2 | t u v u
import { Below, Low, reset, show, Shown, Sub } from "@test/base";
import { Low as Again, Mid, raise } from "@test/mid";

class Mine extends Sub {
  static use(): string {
    this.s = "m";
    return `${this.s}${super.s}${Low.s}`;
  }
}

function state(): string {
  return `${Sub.s}${Low.s}${Mid.s}${Mine.s} ${Sub.count} ${Again.count} ${Mid.count} ${Mine.count}`;
}

function main(): string {
  const out = [state()];
  reset();
  Low.s = "z";
  Mine.count = 6;
  out.push(state());
  const again: (typeof Sub)["s"] = Again.s;
  out.push(`${again} ${Mid.both()}`);
  const used = Mine.use();
  raise();
  Mid.count = 7;
  Mine["count"] += 1;
  out.push(state());
  const key: keyof typeof Sub = "count";
  out.push(`${used} ${Sub[key]}`);
  Low.mode = "off";
  Mid.list = [1, 2, 3];
  out.push(`${Sub.mode} ${Low.mode} ${Mine.mode} ${Mid.list.length} ${Sub.list.length}`);
  const before = Below.text;
  show("u");
  const through = Below.text;
  Below.text = "v";
  out.push(`${before} ${through} ${Below.text} ${Shown.text}`);
  return out.join(" | ");
}
