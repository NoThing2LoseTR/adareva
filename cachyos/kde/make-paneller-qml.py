import json, sys
src, out = sys.argv[1], sys.argv[2]
text = open(src, encoding='utf-8').read()
with open(out, 'w', encoding='utf-8') as f:
    f.write(".pragma library\nvar SOURCE = " + json.dumps(text) + ";\n")
