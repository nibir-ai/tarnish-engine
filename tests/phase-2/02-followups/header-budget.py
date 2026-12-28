"""Print the same small header with N unrelated rules before its final stylesheet."""
from pathlib import Path
import sys

html = Path(__file__).with_name("header.html").read_text()
count = int(sys.argv[1]) if len(sys.argv) > 1 else 16344
print(html.replace("<!-- earlier rules -->", "<style>" + "q{color:red}" * count + "</style>"))
