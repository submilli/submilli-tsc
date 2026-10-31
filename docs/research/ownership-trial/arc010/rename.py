import re, glob, os
ROOT = '/tmp/arc010/work/crates/ts_goport/'
files = glob.glob(ROOT + 'src/**/*.rs', recursive=True) + glob.glob(ROOT + 'tests/**/*.rs', recursive=True)
n = 0
for p in files:
    s = open(p, encoding='utf8').read()
    if '__cx' not in s and '__n' not in s and 'crate::ast::Ast' not in s and 'ts_goport::ast::Ast' not in s: continue
    o = s
    s = re.sub(r'\b__cx: __cx\b', '__cx', s)
    s = s.replace("pub __cx: &'static crate::ast::Ast,", "pub(crate) __cx: &'static crate::ast::Ast,")
    s = re.sub(r'\|__n\| get_diagnostic_path\(([^,]+), __n\)', r'|d| get_diagnostic_path(\1, d)', s)
    s = re.sub(r'\|__n\| report\(__cx, __n\)', r'|live| report(__cx, live)', s)
    s = re.sub(r'\b__n\b', 'n', s)
    s = re.sub(r'\b__cx\b', 'ast', s)
    # the type by its short name
    s = re.sub(r"(?:crate|ts_goport)::ast::Ast\b", 'Ast', s)
    if s != o:
        open(p, 'w', encoding='utf8').write(s); n += 1
print('files', n)
