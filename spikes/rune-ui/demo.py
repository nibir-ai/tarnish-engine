"""Loopback-only input and scrolling fixture. Run with python3 demo.py."""
from html import escape
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, urlsplit


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        request = urlsplit(self.path)
        if request.path != "/":
            return self.send_error(404)
        query = escape(parse_qs(request.query).get("q", [""])[0][:100])
        rows = "".join(
            f'<p><b>{i:02}</b> &nbsp; {title}</p>'
            for i, title in enumerate(
                ["The old road", "A quiet valley", "Beyond the gate", "Distant hills",
                 "A watchtower at dusk", "Ruins in the mist"] * 6, 1
            )
        )
        body = f"""<!doctype html><meta charset="utf-8"><title>Field notes</title>
<style>
body {{ margin:0; color:#27271f; background:#f5f1e7; font:17px/1.5 sans-serif }}
main {{ width:720px; margin:36px auto }}
h1 {{ font:bold 44px/1.1 serif; margin:0 0 22px }}
form {{ display:flex; gap:12px; margin-bottom:32px }}
input,button {{ box-sizing:border-box; height:42px; padding:8px 12px; font:16px sans-serif }}
input {{ width:430px; background:white; border:1px solid #8a806a }}
button {{ width:110px; background:#36362e; color:white }}
p {{ padding:16px 0; margin:0; border-top:1px solid #d8d2be }}
b,a {{ color:#775516 }}
</style>
<main><h1>Field notes</h1>
<form action="/" method="get"><input type="search" name="q" placeholder="Search notes"><button>Search</button></form>
{f'<p>Received <strong>{query}</strong></p>' if query else ''}
<a href="/?q=archive">Open the archive</a>{rows}</main>""".encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    HTTPServer(("127.0.0.1", 39478), Page).serve_forever()
