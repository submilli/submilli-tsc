// result: a 1 none a
import { Base } from "@test/base";

class Mine extends Base {}

function main(): string {
  const first = `${Base.label}`;
  Mine.label = "x";
  const n = Mine.label?.length ?? 0;
  Base.label = undefined;
  return `${first} ${n} ${Base.label ?? "none"} ${first}`;
}
