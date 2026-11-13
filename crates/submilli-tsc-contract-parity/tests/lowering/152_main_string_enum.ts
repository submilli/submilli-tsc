// result: D
// `main` returns a member of a script's string enum.
enum Dir {
  Up = "U",
  Down = "D",
}
function main(): Dir {
  return Dir.Down;
}
