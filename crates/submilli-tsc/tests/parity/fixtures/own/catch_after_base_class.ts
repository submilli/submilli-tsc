// DIA-004 own fixture (P-0706): a clause after one for its base class.
class HttpError extends Error {}
class NotFound extends HttpError {}
try {
  console.log("run");
} catch (e: HttpError) {
  console.log("http");
} catch (e: NotFound) {
  console.log("missing");
}
