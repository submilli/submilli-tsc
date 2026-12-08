// result: I am sub 7 1 1 5 shown:sub 6 hidden named base-tag 100|11 11 1|abc:sub 11 1|1 101 100|I am sub 7 40 1 named base-tag
import { Base, Sub, bumpSub, shownLast } from "@test/lib";
import { viaPackage } from "@test/mid";

function main(): string {
  const first = `${Sub.describe()} ${Sub.plain()} ${Sub.count} ${Base.count} ${Sub.fixed} ${Sub.shown} ${Sub.fixedPlus} ${Sub.hidden()} ${Sub.named()} ${Sub.hiddenCount}`;
  const bumped = bumpSub();
  const second = `${bumped} ${Sub.count} ${Base.count}`;
  Sub.shown = "abc";
  const third = `${shownLast()} ${Sub.count} ${Base.count}`;
  Sub.hiddenCount += 1;
  const fourth = `${Base.count} ${Sub.hiddenCount} ${Base.hiddenCount}`;
  Sub.count = 1;
  return `${first}|${second}|${third}|${fourth}|${viaPackage()}`;
}
