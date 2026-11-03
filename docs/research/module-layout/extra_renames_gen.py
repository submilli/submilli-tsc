import re,ast
s=open('/tmp/arc006/tools/stage_b.py').read()
words=s[s.index('WORDS = {'):s.index('WORD_RX =')]
d=ast.literal_eval(words[len('WORDS = '):].strip())
out=open('/tmp/arc006/tools/extra_renames.tsv','w')
for k,v in d.items():
    out.write(f"{k}\t{v}\n")
out.write("goport_util\tsubmilli_tsc_util\n")
out.write("goport_core\tsubmilli_tsc_compiler\n")
