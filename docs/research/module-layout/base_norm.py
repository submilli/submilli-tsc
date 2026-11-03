"""A copy of the base with the path and word rewrites only, for movecheck."""
import ast, glob, os, re, sys
root = sys.argv[1]
os.chdir(root)
os.makedirs('crates/ts_goport', exist_ok=True)
os.rename('src', 'crates/ts_goport/src')
src = open('/tmp/arc006/tools/apply_layout.py').read().replace('\nmain()\n', '\n')
g = {'__name__': 'x', '__file__': '/tmp/arc006/tools/apply_layout.py'}
exec(compile(src, 'apply_layout.py', 'exec'), g)
g['rewrite_paths'](g['read_sources']())
s = open('/tmp/arc006/tools/stage_b.py').read()
TEXT = eval(s[s.index('TEXT = [') + 7:s.index('# whole words')].strip())
WORDS = ast.literal_eval(s[s.index('WORDS = {') + 8:s.index('WORD_RX =')].strip())
RX = re.compile(r"\b(" + "|".join(sorted(map(re.escape, WORDS), key=len, reverse=True)) + r")\b")
for p in glob.glob('crates/ts_goport/src/**/*.rs', recursive=True):
    t = open(p).read()
    n = t
    for a, b in TEXT:
        n = n.replace(a, b)
    n = RX.sub(lambda m: WORDS[m.group(1)], n)
    if n != t:
        open(p, 'w').write(n)
