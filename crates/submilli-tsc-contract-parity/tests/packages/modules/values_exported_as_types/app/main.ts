// result: 14 60 70 false 4 x,x tag 21
import type { count, pair, sizes, tag } from "@t/base";
import { apply, resize, type scale } from "@t/base";
import { again, type Mode, type Scale } from "@t/mid";
import { resize as valued } from "@t/top";

function main(): string {
  const half: typeof scale = (n, by) => n * by * 3;
  const same: typeof Scale = resize;
  const own: typeof sizes = { small: 1, large: again(7, 10) };
  const mode: Mode = { fast: false };
  const other: typeof Mode = mode;
  const n: typeof count = 4;
  const twice: typeof pair = <T>(value: T): [T, T] => [value, value];
  const t: typeof tag = "tag";
  return `${apply(same, 7)} ${apply(half, 10)} ${own.large} ${other.fast} ${n} ${twice("x").join(",")} ${t} ${valued(7, 3)}`;
}
