import json, sys
from collections import Counter

issues = json.load(open(sys.argv[1]))
open_ones = [i for i in issues if i["state"] == "OPEN"]
print(f"{len(issues)} issues, {len(open_ones)} open")
labels = Counter(l["name"] for i in issues for l in i["labels"])
for name, count in sorted(labels.items(), key=lambda x: (-x[1], x[0])):
    print(f"{count:4} {name}")
for i in sorted(open_ones, key=lambda i: i["createdAt"])[:5]:
    print(f'#{i["number"]} {i["createdAt"][:10]} {i["title"][:50]}')
