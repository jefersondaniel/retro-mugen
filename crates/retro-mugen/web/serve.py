#!/usr/bin/env python3
"""A development server for the web build that answers HTTP Range requests.

    python3 crates/retro-mugen/web/serve.py [--port 3000] [--directory crates/retro-mugen/web]

The game reads characters' sprite files in parts, with `Range` requests:
the select screen reads only the portraits it shows. `python3 -m
http.server` ignores `Range` and sends the whole file, so the first portrait
read of each character downloads its whole sprite file. This server sends
just the part asked for, with `206 Partial Content`.

Files are sent with `Last-Modified` and `Cache-Control: no-cache`: the browser
keeps what it fetched and asks again each time, so an edited file is seen at
once and an unchanged one costs a `304 Not Modified`.

Options:
  --isolate       send the COOP and COEP headers, for precise browser timers
  --log FILE      append one line per request: method, path, status, bytes sent, range

Only for development on your own machine: it serves the folder as it is.
"""

import argparse
import email.utils
import http.server
import os
import posixpath
import re
import sys

RANGE_PATTERN = re.compile(r"^bytes=(\d*)-(\d*)$")
COPY_CHUNK = 64 * 1024


class Handler(http.server.SimpleHTTPRequestHandler):
    # Keeps connections open between requests, as browsers expect.
    protocol_version = "HTTP/1.1"
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".wasm": "application/wasm",
        ".js": "text/javascript",
    }

    def end_headers(self):
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Cache-Control", "no-cache")
        if self.server.isolate:
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        super().end_headers()

    def do_GET(self):
        self.answer(send_body=True)

    def do_HEAD(self):
        self.answer(send_body=False)

    def answer(self, send_body):
        path = self.translate_path(self.path)
        if os.path.isdir(path):
            # The game never lists folders: answer only their index page.
            path = os.path.join(path, "index.html")
        if not os.path.isfile(path):
            return self.finish_error(404)
        size = os.path.getsize(path)
        modified = int(os.path.getmtime(path))
        if self.not_modified_since(modified):
            # The browser's copy is current: it answers ranges from it too.
            self.send_response(304)
            self.end_headers()
            return self.record(304, 0)
        part = self.requested_part(size)
        if part == "unsatisfiable":
            self.send_response(416)
            self.send_header("Content-Range", f"bytes */{size}")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return self.record(416, 0)
        first, last = part if part else (0, size - 1)
        length = max(0, last - first + 1)
        self.send_response(206 if part else 200)
        self.send_header("Content-Type", self.guess_type(path))
        self.send_header("Content-Length", str(length))
        self.send_header("Last-Modified", email.utils.formatdate(modified, usegmt=True))
        if part:
            self.send_header("Content-Range", f"bytes {first}-{last}/{size}")
        self.end_headers()
        sent = 0
        if send_body and length:
            with open(path, "rb") as file:
                file.seek(first)
                while sent < length:
                    chunk = file.read(min(COPY_CHUNK, length - sent))
                    if not chunk:
                        break
                    self.wfile.write(chunk)
                    sent += len(chunk)
        self.record(206 if part else 200, sent)

    def not_modified_since(self, modified):
        """Whether the request holds a copy no older than `modified`."""
        header = self.headers.get("If-Modified-Since")
        if not header:
            return False
        try:
            since = email.utils.parsedate_to_datetime(header).timestamp()
        except (TypeError, ValueError):
            return False
        return modified <= since

    def requested_part(self, size):
        """The byte range asked for, as (first, last) both included; None for
        the whole file (no Range, several ranges, or one this server reads as
        the whole file); "unsatisfiable" when it starts past the end."""
        header = self.headers.get("Range")
        if not header:
            return None
        match = RANGE_PATTERN.match(header.strip())
        if not match or match.group(1) == match.group(2) == "":
            return None
        start, end = match.groups()
        if start == "":
            # The last `end` bytes.
            count = int(end)
            return (max(0, size - count), size - 1) if count else "unsatisfiable"
        first = int(start)
        if first >= size:
            return "unsatisfiable"
        last = min(int(end), size - 1) if end else size - 1
        return (first, last) if last >= first else None

    def finish_error(self, status):
        self.send_response(status)
        self.send_header("Content-Length", "0")
        self.end_headers()
        self.record(status, 0)

    def record(self, status, sent):
        if self.server.log:
            range_header = self.headers.get("Range", "-")
            self.server.log.write(f"{self.command} {self.path} {status} {sent} {range_header}\n")
            self.server.log.flush()

    def log_message(self, format, *args):
        if not self.server.quiet:
            super().log_message(format, *args)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--port", type=int, default=3000)
    parser.add_argument("--bind", default="127.0.0.1")
    parser.add_argument("--directory", default=os.path.dirname(os.path.abspath(__file__)))
    parser.add_argument("--isolate", action="store_true")
    parser.add_argument("--log")
    parser.add_argument("--quiet", action="store_true")
    options = parser.parse_args()
    os.chdir(options.directory)
    server = http.server.ThreadingHTTPServer((options.bind, options.port), Handler)
    server.isolate = options.isolate
    server.quiet = options.quiet
    server.log = open(options.log, "a") if options.log else None
    print(f"serving {posixpath.abspath(options.directory)} at http://{options.bind}:{options.port}/", file=sys.stderr)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
