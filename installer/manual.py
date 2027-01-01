"""MANUAL.md -> Verbatim-Manual.pdf. Needs python-markdown and Chrome: python3 installer/manual.py"""
import markdown, pathlib, subprocess, tempfile, sys
root = pathlib.Path(__file__).resolve().parent.parent
body = markdown.markdown((root / "MANUAL.md").read_text("utf-8"), extensions=["tables", "sane_lists"], tab_length=3)
css = """@page{size:A4;margin:18mm 18mm 16mm}body{font:11pt/1.5 'Segoe UI','Liberation Sans',Arial,sans-serif;color:#14232d}
h1{font-size:26pt;margin:0 0 4pt}h2{font-size:16pt;margin:20pt 0 6pt;padding-top:8pt;border-top:1.5pt solid #14232d;break-after:avoid}h3{font-size:12.5pt;margin:13pt 0 4pt;break-after:avoid}
p,li{orphans:3;widows:3}li{margin:2pt 0}table{border-collapse:collapse;width:100%;margin:8pt 0}th,td{border:.6pt solid #b9c4ca;padding:5pt 7pt;text-align:left;vertical-align:top}th{background:#e6ebee}tr{break-inside:avoid}
blockquote{margin:10pt 0;padding:7pt 11pt;background:#f1f4f6;border-left:4pt solid #1b6fb3}code{font-size:10pt;white-space:nowrap}a{color:#1b6fb3}"""
with tempfile.TemporaryDirectory() as d:
    h = pathlib.Path(d) / "m.html"
    h.write_text(f"<!doctype html><html lang=en><meta charset=utf-8><title>Verbatim user manual</title><style>{css}</style>{body}", "utf-8")
    subprocess.run([sys.argv[1] if len(sys.argv) > 1 else "google-chrome", "--headless", "--no-sandbox", "--disable-gpu", "--no-pdf-header-footer", f"--print-to-pdf={root / 'Verbatim-Manual.pdf'}", h.as_uri()], check=True, capture_output=True)
