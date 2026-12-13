// A namespace function called with too few arguments.
namespace Text {
  export function join(sep: string, ...parts: string[]): string {
    return parts.join(sep);
  }
}
Text.join();
