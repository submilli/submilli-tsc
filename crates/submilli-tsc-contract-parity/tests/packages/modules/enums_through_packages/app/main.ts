// result: low high low high 2 null 2 true warm:Warm cold:Cold one two 2 up down
import { type Level as Lib, low, Tone } from "@t/lib";
import { Level, Shade, high, type Box } from "@t/a";
import { Level as Own, Rank, type T, "a#b" as Q } from "@t/z";
import type { Tone as ToneType } from "@t/z";

function name(l: Lib): string {
  switch (l) {
    case Level.Low:
      return "low";
    case Level.High:
      return "high";
  }
}

function byType(l: T): string {
  switch (l) {
    case Rank.Low:
      return "low";
    case Level.High:
      return "high";
  }
}

function above(l: Lib): Rank.High | null {
  if (l === Rank.Low) {
    const same: Level.Low = l;
    return same === Level.Low ? null : null;
  }
  return l;
}

function tone(t: ToneType): string {
  switch (t) {
    case Q.Warm:
      return `${t}:Warm`;
    case Shade.Cold:
      return `${t}:Cold`;
  }
}

function own(o: Own): string {
  switch (o) {
    case Own.Up:
      return "up";
    case Own.Down:
      return "down";
  }
}

const words: Record<Lib, string> = { [Level.Low]: "one", [Rank.High]: "two" };

function main(): string {
  const box: Box = { level: Level.Low, only: Rank.High };
  const levels: Lib[] = [Level.Low, Rank.High];
  return [
    name(low()), name(high()), byType(low()), byType(Rank.High),
    String(above(high())), String(above(low())), box.only, box.level === Rank.Low,
    tone(Tone.Warm), tone(Q.Cold), words[Rank.Low], words[high()],
    levels.length, own(Own.Up), own(Own.Down),
  ].join(" ");
}
