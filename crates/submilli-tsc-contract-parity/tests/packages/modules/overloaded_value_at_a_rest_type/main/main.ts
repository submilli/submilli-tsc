// result: a/1 a/undefined
import { label } from "@t/ov";

function main(): string {
  const held: (name: string, ...levels: number[]) => string = label;
  return `${held("a", 1, 2)} ${held("a")}`;
}
