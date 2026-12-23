// result: f1
import { "finalizer:argument" as f, one } from "@t/fin";

function main(): string {
  return `${f()}${one()}`;
}
