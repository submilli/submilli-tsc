// result: a/1 a/undefined b/2,1 b/0,1 x,y,z x
import { at, every, label } from "@t/ov";

function main(): string {
  const held: (name: string, ...levels: number[]) => string = label;
  const later: (name: string, ...levels: number[]) => string = at;
  const earlier: (first: string, ...names: string[]) => string = every;
  return `${held("a", 1, 2)} ${held("a")} ${later("b", 2, 7)} ${later("b", 0, 7)} ${earlier("x", "y", "z")} ${earlier("x")}`;
}
