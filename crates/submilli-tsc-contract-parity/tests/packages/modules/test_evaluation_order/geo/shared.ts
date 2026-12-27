import { log } from "@t/log";
import { base } from "./reached";

log("shared");

export let count: number = base + 1;

export function bump(): number {
  count = count + 1;
  return count;
}
