import { greeting, times, target, loud } from "./config";

/** Greets the configured target. */
export function greet(): string {
  const text = `${greeting} ${target};`.repeat(times);
  return loud ? text.toUpperCase() : text;
}
