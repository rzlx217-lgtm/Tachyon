"""Verify a Quantum Voyages draft and attach a tested build by release ID.

There is intentionally no create, replace, tag or publish operation here.
Use only with a pre-existing draft containing the non-sensitive guide.
"""
import argparse
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import subprocess
from urllib.parse import quote, urlsplit

REPO = "rzlx217-lgtm/Tachyon"
FILES = ("Tachyon-Quantum-Voyages-Android-arm64.apk", "Tachyon-Quantum-Voyages-Windows-x64.zip")
GUIDE = "BACA-DULU.md"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def digest(path):
    with path.open("rb") as stream:
        return "sha256:" + hashlib.file_digest(stream, "sha256").hexdigest()


def hidden(url, binary=False):
    # No authentication, cookies, proxy configuration, redirects or signed URL logging.
    link = urlsplit(url)
    require(link.scheme == "https" and link.netloc in {"github.com", "api.github.com"}, "Invalid check URL")
    conn = http.client.HTTPSConnection(link.netloc, timeout=30)
    try:
        headers = {"User-Agent": "QuantumVoyages-draft-check"}
        if binary:
            headers["Accept"] = "application/octet-stream"
        conn.request("GET", link.path, headers=headers)
        response = conn.getresponse()
        require(response.status == 404, f"Expected anonymous 404 from {link.netloc}, got {response.status}")
    finally:
        conn.close()


def inspect(release, sha, token):
    require(re.fullmatch("[a-f0-9]{40}", sha), "Invalid commit")
    require(release > 0, "Expected the numeric draft release ID")
    tag = "quantum-voyages-test-" + sha[:12]
    route = f"/repos/{REPO}/releases/{release}"
    conn = http.client.HTTPSConnection("api.github.com", timeout=45)
    try:
        conn.request("GET", route, headers={
            "Authorization": "Bearer " + token,
            "Accept": "application/vnd.github+json",
            "User-Agent": "QuantumVoyages-draft-check",
        })
        resp = conn.getresponse()
        require(resp.status == 200, f"Cannot verify draft ({resp.status})")
        info = json.loads(resp.read())
    finally:
        conn.close()
    require(info["id"] == release and info["tag_name"] == tag and info["target_commitish"] == sha,
            "Unexpected draft or source revision")
    require(info["draft"] is True and info["prerelease"] is True and info["published_at"] is None,
            "The target must be an unpublished draft")
    assets = {asset["name"]: asset for asset in info["assets"]}
    require(GUIDE in assets and len(assets) == len(info["assets"]), "Missing or duplicate guide")
    require(assets.keys() <= {GUIDE, *FILES, "SHA256SUMS.txt"}, "Unexpected asset")
    require(assets[GUIDE]["digest"] == digest(Path("docs/tachyon/quantum-voyages.md")),
            "Guide must match this revision")
    hidden("https://api.github.com" + route)
    hidden(f"https://api.github.com/repos/{REPO}/releases/tags/{tag}")
    hidden(info["html_url"])
    hidden(f"https://github.com/{REPO}/releases/tag/{tag}")
    for name, asset in assets.items():
        require(asset["state"] == "uploaded" and asset["size"] > 0, "Incomplete asset")
        hidden(f"https://api.github.com/repos/{REPO}/releases/assets/{int(asset['id'])}", True)
        hidden(asset["browser_download_url"], True)
        canonical = f"https://github.com/{REPO}/releases/download/{tag}/{quote(name)}"
        if canonical != asset["browser_download_url"]:
            hidden(canonical, True)
    print(f"Unpublished draft confirmed. Anonymous GET returned 404 for release and {len(assets)} assets.")
    return assets


def upload(release, sha, token, path):
    name = path.name
    require(name in (*FILES, "SHA256SUMS.txt") and path.is_file() and not path.is_symlink(), "Unexpected upload")
    expected = digest(path)
    size = path.stat().st_size
    require(size > 0, "Empty upload")
    assets = inspect(release, sha, token)
    if name not in assets:
        route = f"/repos/{REPO}/releases/{release}/assets?name={quote(name)}"
        conn = http.client.HTTPSConnection("uploads.github.com", timeout=480)
        try:
            with path.open("rb") as stream:
                conn.request("POST", route, body=stream, headers={
                    "Authorization": "Bearer " + token,
                    "Content-Length": str(size),
                    "Content-Type": "application/octet-stream",
                    "User-Agent": "QuantumVoyages-draft-upload",
                })
            resp = conn.getresponse()
            require(resp.status == 201, f"Draft upload failed ({resp.status})")
            require(json.loads(resp.read())["name"] == name, "Unexpected asset name")
        finally:
            conn.close()
        assets = inspect(release, sha, token)
    require(assets[name]["digest"] == expected and assets[name]["size"] == size, "Asset mismatch")
    print(name, size, expected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("id", type=int)
    parser.add_argument("sha")
    parser.add_argument("--upload", type=Path)
    args = parser.parse_args()
    if os.environ.get("GITHUB_ACTIONS") == "true":
        require(os.environ["GITHUB_REPOSITORY"] == REPO and os.environ["GITHUB_SHA"] == args.sha
                and os.environ["GITHUB_REF"] in {"refs/heads/feature/create-quantum-voyages",
                                                "refs/heads/feature/quantum-crew-flight"}
                and os.environ["GITHUB_EVENT_NAME"] == "workflow_dispatch", "Wrong runner context")
        token = os.environ["GH_TOKEN"]
    else:
        token = subprocess.check_output(["gh", "auth", "token", "--hostname", "github.com"], text=True).strip()
    if args.upload:
        upload(args.id, args.sha, token, args.upload)
    else:
        inspect(args.id, args.sha, token)


if __name__ == "__main__":
    main()
