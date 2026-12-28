"""Generate a long mixed-inline page. Pass --compact to show both probes on screen."""
import sys

print("""<!doctype html>
<meta charset="utf-8">
<title>Mixed inline budget probes</title>
<style>
  body {margin:16px;font:16px/24px "Liberation Mono", monospace}
  div {width:252px;background:#edf3fa;margin-bottom:10px}
  b {display:inline-block;background:#24536f;color:white;width:72px;text-align:center}
  section {width:700px}
  section div {width:660px}
</style>""")
if "--compact" in sys.argv:
    print("<style>section {height:0;overflow:hidden}</style>")

# Each probe costs 4 separators. The first one plus 5,996 more uses all 6,000.
probe = '<div><b>Box</b> <a href="#end">one two three four five</a></div>'
print("Before the fillers", probe)
print("<section>")
for n in [60] * 99 + [56]:
    print("<div><b>Box</b> " + " ".join(["word"] * (n + 1)) + "</div>")
print("</section>")
print("After the fillers", probe)
print('<footer id="end">End of document</footer>')
