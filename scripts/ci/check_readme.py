"""Check repository-local README links, including light and dark image sources."""
from html.parser import HTMLParser
from pathlib import Path
import re
from urllib.parse import unquote, urlsplit


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.targets = []

    def handle_starttag(self, tag, attrs):
        for key, value in attrs:
            if key in ("href", "src") and value:
                self.targets.append(value)
            if key == "srcset" and value:
                self.targets.extend(item.split()[0] for item in value.split(",") if item.strip())


def check(root):
    text = (root / "README.md").read_text(encoding="utf-8")
    html = Links()
    html.feed(text)
    targets = html.targets + re.findall(r"\]\(([^)\s]+)\)", text)
    for target in targets:
        url = urlsplit(target)
        if url.scheme or url.netloc or not url.path:
            continue
        path = (root / unquote(url.path).lstrip("/")).resolve()
        if not path.is_relative_to(root) or not path.exists():
            raise ValueError(f"Missing or external local README target: {target!r}")
        if path.suffix.lower() == ".png":
            with path.open("rb") as f:
                if f.read(8) != b"\x89PNG\r\n\x1a\n":
                    raise ValueError(f"Invalid README image: {target!r}")


if __name__ == "__main__":
    check(Path(__file__).resolve().parents[2])
