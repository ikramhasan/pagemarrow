set -e; cd "$(dirname "$0")/.."
for c in $@; do python3 -Ic "
import json;L=[json.loads(l) for l in open('data/c/$c/gt.jsonl')]
for k in range(4): open(f'data/train/$c.{k}.list','w').write(''.join(f'data/c/$c/html/{d[\"id\"]}.html\t{d.get(\"url\") or \"\"}\n' for d in L[k::4]))"
for k in 0 1 2 3; do target/release/dump tokens data/train/$c.$k.list data/train/$c.$k.tok & done; wait; done
