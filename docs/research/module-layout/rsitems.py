"""Split a Rust source file into items, keeping exact text.

An item owns the comments and blank lines before it, and a comment that
follows it on its last line. Nothing in a file is outside an item except the
inner attributes and `//!` header and the tail of trivia after the last item.
"""
import re
from dataclasses import dataclass, field

IDENT = re.compile(r"[A-Za-z_][A-Za-z_0-9]*")
RAWSTR = re.compile(r'(?:b|c)?r(#*)"')
BYTESTR = re.compile(r'(?:b|c)"')
CHAR = re.compile(r"(?:b)?'(\\(?:[^xu]|x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\})|[^\\'\n])'")
NUM = re.compile(r"[0-9][0-9a-zA-Z_]*(\.[0-9][0-9a-zA-Z_]*)?")


def tokens(src, start=0, end=None):
    """Yield (kind, start, end): kinds 'c' comment, 'i' ident, 'p' punct, 's' string/char, 'n' number."""
    i = start
    n = len(src) if end is None else end
    while i < n:
        c = src[i]
        if c in " \t\r\n":
            i += 1
            continue
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            yield ("c", i, j)
            i = j
            continue
        if src.startswith("/*", i):
            d = 1
            j = i + 2
            while d and j < n:
                if src.startswith("/*", j):
                    d += 1
                    j += 2
                elif src.startswith("*/", j):
                    d -= 1
                    j += 2
                else:
                    j += 1
            yield ("c", i, j)
            i = j
            continue
        m = RAWSTR.match(src, i)
        if m and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            close = '"' + m.group(1)
            j = src.find(close, m.end()) + len(close)
            yield ("s", i, j)
            i = j
            continue
        m = BYTESTR.match(src, i)
        if c == '"' or (m and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_"))):
            j = i + (1 if c == '"' else 2)
            while src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            yield ("s", i, j + 1)
            i = j + 1
            continue
        m = CHAR.match(src, i)
        if m and (c == "'" or c == "b") and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            yield ("s", i, m.end())
            i = m.end()
            continue
        if c == "'":
            m = IDENT.match(src, i + 1)
            yield ("i", i, m.end())  # lifetime
            i = m.end()
            continue
        m = IDENT.match(src, i)
        if m:
            yield ("i", i, m.end())
            i = m.end()
            continue
        m = NUM.match(src, i)
        if m:
            yield ("n", i, m.end())
            i = m.end()
            continue
        yield ("p", i, i + 1)
        i += 1


@dataclass
class Item:
    start: int  # with leading trivia
    code: int  # first token
    end: int  # past the last token (and its same-line comment)
    kind: str
    name: str
    text: str = ""
    children: list = field(default_factory=list)
    body_open: int = -1  # position after `{` of an impl/trait/mod
    body_close: int = -1  # position of its `}`


KEYWORDS = {"pub", "async", "unsafe", "extern", "default"}


def classify(src, toks):
    """toks: list of non-comment tokens of the item."""
    i = 0
    n = len(toks)

    def text(k):
        return src[toks[k][1] : toks[k][2]]

    # attributes
    while i < n and text(i) == "#":
        i += 1
        if text(i) == "!":
            i += 1
        d = 0
        while True:
            t = text(i)
            i += 1
            if t == "[":
                d += 1
            elif t == "]":
                d -= 1
                if d == 0:
                    break
    # visibility
    if text(i) == "pub":
        i += 1
        if i < n and text(i) == "(":
            while text(i) != ")":
                i += 1
            i += 1
    while text(i) in ("async", "unsafe", "default", "extern") or (
        text(i) == "const" and text(i + 1) in ("fn", "unsafe", "async", "extern")
    ):
        if text(i) == "extern" and toks[i + 1][0] == "s":
            i += 1
        i += 1
    k = text(i)
    if k in ("fn", "struct", "enum", "union", "trait", "type", "mod", "const", "static"):
        name = text(i + 1)
        if name == "mut":
            name = text(i + 2)
        return k, name
    if k == "use":
        return "use", src[toks[i][1] : toks[-1][2]]
    if k == "impl":
        hdr = src[toks[i][1] : toks[-1][2]].split("{")[0]
        return "impl", " ".join(hdr.split())
    if k == "macro_rules":
        return "macro_rules", text(i + 2)
    # macro invocation
    return "macro", k


def parse_items(src, start=0, end=None, first=True):
    end = len(src) if end is None else end
    items = []
    toks = tokens(src, start, end)
    pos = start
    while True:
        # leading trivia
        tok = next(toks, None)
        while tok is not None and tok[0] == "c":
            tok = next(toks, None)
        if tok is None:
            return items, pos
        code = tok[1]
        cur = []
        depth = 0
        ended = False
        # keyword decides whether a closing brace ends the item
        # gather until end
        needs_semi = None
        while tok is not None:
            k, s, e = tok
            if k != "c":
                cur.append(tok)
                t = src[s:e]
                if needs_semi is None and k == "i":
                    # first keyword outside attributes
                    pass
                if t in "([{" and k == "p":
                    depth += 1
                elif t in ")]}" and k == "p":
                    depth -= 1
                    if depth == 0 and t == "}":
                        kind_ = classify_try(src, cur)
                        if kind_ not in ("const", "static", "type", "use"):
                            ended = True
                            break
                    if depth == 0 and t == "]" and is_attr_only(src, cur):
                        pass
                elif t == ";" and k == "p" and depth == 0:
                    ended = True
                    break
            tok = next(toks, None)
        assert ended, ("unterminated item", src[code:code + 80])
        item_end = cur[-1][2]
        # same-line trailing comment
        m = re.compile(r"[ \t]*(//[^\n]*|/\*[^\n]*\*/[ \t]*)(?=\n|$)").match(src, item_end)
        if m:
            item_end = m.end()
            # keep the token stream in step
            toks = tokens(src, item_end, end)
        kind, name = classify(src, cur)
        item = Item(pos, code, item_end, kind, name, src[pos:item_end])
        if kind in ("impl", "trait", "mod") and src[cur[-1][1]] == "}":
            # body
            d = 0
            for t in cur:
                c = src[t[1]:t[2]]
                if t[0] == "p" and c == "{" and body_open_ok(src, cur, t):
                    item.body_open = t[2]
                    break
            item.body_close = cur[-1][1]
        items.append(item)
        pos = item_end


def is_attr_only(src, cur):
    return False


def body_open_ok(src, cur, t):
    # the first `{` not inside (), [] or <>: headers hold no other brace except const generics
    d = 0
    for x in cur:
        if x is t:
            return d == 0
        c = src[x[1]:x[2]]
        if x[0] == "p":
            if c in "([":
                d += 1
            elif c in ")]":
                d -= 1
    return False


def classify_try(src, cur):
    try:
        return classify(src, cur)[0]
    except IndexError:
        return "?"


def split_header(src):
    """The file header: leading `//!` lines, `#![..]`, up to the first item's comment block."""
    i = 0
    n = len(src)
    while i < n:
        j = src.find("\n", i)
        j = n if j < 0 else j
        line = src[i:j].strip()
        if line.startswith("//!") or line.startswith("#![") or line == "":
            i = j + 1
            continue
        break
    return i
