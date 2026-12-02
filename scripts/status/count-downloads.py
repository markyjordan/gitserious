#!/usr/bin/env python3
"""Print a shields.io endpoint badge for gitserious installs across channels.

Usage: count-downloads.py RELEASES_JSON CRATE_JSON

RELEASES_JSON is `gh api --paginate --slurp repos/OWNER/REPO/releases`: a list
of pages, each a list of releases. CRATE_JSON is
https://crates.io/api/v1/crates/gitserious.
"""
import json
import re
import sys

# A curl install also fetches install.sh and the archive's .sha256, and every
# release carries a source archive, so only a native archive is one install.
BINARY_ARCHIVE = re.compile(
    r"gitserious-\d+\.\d+\.\d+(?:-rc\d+)?-[a-z0-9_]+(?:-[a-z0-9_]+){2,3}"
    r"\.(?:tar\.gz|zip)"
)
METRIC_PREFIXES = ("k", "M", "G")


def fail(message):
    raise SystemExit(f"count-downloads: {message}")


def load(path):
    try:
        with open(path, encoding="utf-8") as handle:
            return json.load(handle)
    except (OSError, ValueError) as error:
        fail(f"cannot read {path}: {error}")


def count(value, where):
    if type(value) is not int or value < 0:
        fail(f"{where} is not a download count: {value!r}")
    return value


def release_downloads(pages):
    if not isinstance(pages, list):
        fail("releases JSON is not a list of pages")
    total = 0
    for page in pages:
        if not isinstance(page, list):
            fail("releases page is not a list")
        for release in page:
            assets = release.get("assets") if isinstance(release, dict) else None
            if not isinstance(assets, list):
                fail("release has no assets list")
            for asset in assets:
                name = asset.get("name") if isinstance(asset, dict) else None
                if not isinstance(name, str):
                    fail("release asset has no name")
                downloads = count(asset.get("download_count"), name)
                if BINARY_ARCHIVE.fullmatch(name):
                    total += downloads
    return total


def crate_downloads(document):
    # cargo install fetches every internal crate too, so only the binary
    # crate's count is one install.
    crate = document.get("crate") if isinstance(document, dict) else None
    if not isinstance(crate, dict) or crate.get("name") != "gitserious":
        fail("crate JSON does not describe the gitserious crate")
    return count(crate.get("downloads"), "gitserious crate downloads")


def metric(n):
    """Match shields.io's metric() so the badge reads like other shields."""
    for index in reversed(range(len(METRIC_PREFIXES))):
        power = 1000 ** (index + 1)
        if n < power:
            continue
        tenths = (n * 10 + power // 2) // power
        if tenths < 100 and tenths % 10:
            return f"{tenths // 10}.{tenths % 10}{METRIC_PREFIXES[index]}"
        whole = (n + power // 2) // power
        if whole < 1000 or index + 1 == len(METRIC_PREFIXES):
            return f"{whole}{METRIC_PREFIXES[index]}"
        return f"1{METRIC_PREFIXES[index + 1]}"
    return str(n)


def main(argv):
    if len(argv) != 3:
        fail("usage: count-downloads.py RELEASES_JSON CRATE_JSON")
    total = release_downloads(load(argv[1])) + crate_downloads(load(argv[2]))
    badge = {
        "schemaVersion": 1,
        "label": "downloads",
        "message": metric(total),
        "labelColor": "b13b89",
        "color": "ffffff",
    }
    print(json.dumps(badge, separators=(",", ":")))


if __name__ == "__main__":
    main(sys.argv)
