#!/usr/bin/env python3
"""Check tracked macOS apps for upstream updates and open GitHub issues.

Uses only the Python standard library so it runs instantaneously on any CI runner.
Supports `--dry-run` (prints findings without touching GitHub issues) and
`--self-test` (runs built-in unit checks on version parsing and formatting).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

USER_AGENT = "unloved-app-update-notifier/1.0"
LABEL_NAME = "app-update"
LABEL_COLOR = "0a7aff"
LABEL_DESC = "Upstream update available for a macOS app tracked by Unloved"


def parse_version(raw: str) -> tuple[int, ...]:
    """Normalize a tag/version like 'v1.19.1' or 'Itsycal-0.15.15' into an int tuple."""
    cleaned = raw.strip()
    m = re.search(r"(\d+(?:\.\d+)*)", cleaned)
    if not m:
        return ()
    return tuple(int(part) for part in m.group(1).split("."))


def version_str(raw: str) -> str:
    m = re.search(r"(\d+(?:\.\d+)*)", raw.strip())
    return m.group(1) if m else raw.strip()


def is_newer(latest: str, current: str) -> bool:
    lv = parse_version(latest)
    cv = parse_version(current)
    if not lv or not cv:
        return False
    width = max(len(lv), len(cv))
    lv = lv + (0,) * (width - len(lv))
    cv = cv + (0,) * (width - len(cv))
    return lv > cv


def http_get_text(url: str, token: str | None = None, accept: str | None = None) -> str:
    headers = {"User-Agent": USER_AGENT}
    if accept:
        headers["Accept"] = accept
    if token and "api.github.com" in url:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=25) as resp:
        return resp.read().decode("utf-8", errors="replace")


def fetch_latest_version(app: dict[str, Any], gh_token: str | None) -> tuple[str, str]:
    """Return (normalized_latest_version, release_url)."""
    src = app["source"]
    if src == "github_release":
        repo = app["repo"]
        url = f"https://api.github.com/repos/{repo}/releases/latest"
        data = json.loads(
            http_get_text(url, token=gh_token, accept="application/vnd.github+json")
        )
        tag = str(data.get("tag_name") or data.get("name") or "")
        html_url = str(data.get("html_url") or f"https://github.com/{repo}/releases")
        ver = version_str(tag)
        if not parse_version(ver):
            raise ValueError(f"Could not parse version from tag {tag!r} for {repo}")
        return ver, html_url

    if src == "html_regex":
        html = http_get_text(app["url"])
        matches = re.findall(app["pattern"], html, flags=re.IGNORECASE)
        if not matches:
            raise ValueError(f"Pattern {app['pattern']!r} matched nothing on {app['url']}")
        best = max(matches, key=parse_version)
        ver = version_str(best)
        rel_url = app.get("release_url_template", app["url"]).format(version=ver)
        return ver, rel_url

    raise ValueError(f"Unsupported app source {src!r} for {app.get('name')}")


def github_request(
    method: str,
    url: str,
    token: str,
    payload: dict[str, Any] | None = None,
) -> Any:
    headers = {
        "User-Agent": USER_AGENT,
        "Accept": "application/vnd.github+json",
        "Authorization": f"Bearer {token}",
        "X-GitHub-Api-Version": "2022-11-28",
    }
    body = None
    if payload is not None:
        headers["Content-Type"] = "application/json"
        body = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(url, data=body, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=25) as resp:
        text = resp.read().decode("utf-8", errors="replace")
        return json.loads(text) if text.strip() else None


def ensure_label(repo: str, token: str) -> None:
    enc = urllib.parse.quote(LABEL_NAME, safe="")
    try:
        github_request("GET", f"https://api.github.com/repos/{repo}/labels/{enc}", token)
    except urllib.error.HTTPError as e:
        if e.code == 404:
            github_request(
                "POST",
                f"https://api.github.com/repos/{repo}/labels",
                token,
                {"name": LABEL_NAME, "color": LABEL_COLOR, "description": LABEL_DESC},
            )
        else:
            raise


def list_open_update_issues(repo: str, token: str) -> list[dict[str, Any]]:
    enc = urllib.parse.quote(LABEL_NAME, safe="")
    url = f"https://api.github.com/repos/{repo}/issues?state=open&labels={enc}&per_page=100"
    res = github_request("GET", url, token)
    return res if isinstance(res, list) else []


def format_issue(app: dict[str, Any], latest: str, rel_url: str) -> tuple[str, str]:
    name = app["name"]
    cur = app["current_version"]
    tier = app.get("tier", "Unknown")
    repo_line = f"- Upstream repo: `https://github.com/{app['repo']}`\n" if app.get("repo") else ""
    asset_line = f"- Asset hint: `{app['asset_hint']}`\n" if app.get("asset_hint") else ""
    title = f"App update available: {name} {cur} -> {latest}"
    body = (
        f"An upstream update was detected for **{name}** (currently **{tier}** in Unloved).\n\n"
        f"- Tracked version: `{cur}`\n"
        f"- Latest version: `{latest}`\n"
        f"- Release / download: {rel_url}\n"
        f"{repo_line}"
        f"{asset_line}\n"
        f"### Checklist\n"
        f"- [ ] Download the updated macOS binary / `.dmg`\n"
        f"- [ ] Run `unloved compatibility <app>` and check for new symbols/frameworks\n"
        f"- [ ] Smoke-test launching and core UI/interactions\n"
        f"- [ ] Update `.github/tracked_apps.json`, `README.md`, `COMPATIBILITY.md`, and `unloved-web`\n"
    )
    return title, body


def run_self_test() -> int:
    assert parse_version("v1.19.1") == (1, 19, 1)
    assert parse_version("Itsycal-0.15.15.zip") == (0, 15, 15)
    assert is_newer("1.20.0", "1.19.1")
    assert is_newer("2.8.1", "2.8.0")
    assert is_newer("7.3", "7.2.1")
    assert not is_newer("2.8.0", "2.8.0")
    assert not is_newer("2.7.9", "2.8.0")
    title, body = format_issue(
        {"name": "Itsycal", "current_version": "0.15.15", "tier": "Gold", "repo": "sfsam/Itsycal"},
        "0.15.16",
        "https://example.invalid/Itsycal-0.15.16.zip",
    )
    assert "Itsycal 0.15.15 -> 0.15.16" in title
    assert "tracked_apps.json" in body
    print("self-test: OK")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument(
        "--manifest",
        default=".github/tracked_apps.json",
        help="Path to tracked apps JSON manifest",
    )
    ap.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", ""))
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()

    if args.self_test:
        return run_self_test()

    manifest_path = Path(args.manifest)
    apps: list[dict[str, Any]] = json.loads(manifest_path.read_text(encoding="utf-8"))
    if not isinstance(apps, list) or not apps:
        raise ValueError(f"{manifest_path} must be a non-empty JSON array")
    for app in apps:
        for req_key in ("name", "current_version", "source"):
            if not app.get(req_key):
                raise ValueError(f"App entry missing required key {req_key!r}: {app}")
        if not parse_version(app["current_version"]):
            raise ValueError(f"Invalid current_version for {app['name']}: {app['current_version']}")

    gh_token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN") or None
    open_issues: list[dict[str, Any]] = []
    if not args.dry_run:
        if not args.repo or not gh_token:
            print("ERROR: --repo (or GITHUB_REPOSITORY) and GITHUB_TOKEN are required", file=sys.stderr)
            return 2
        ensure_label(args.repo, gh_token)
        open_issues = list_open_update_issues(args.repo, gh_token)

    existing_titles = {str(i.get("title", "")) for i in open_issues}
    errors = 0
    updates = 0

    for app in apps:
        name = app["name"]
        cur = app["current_version"]
        try:
            latest, rel_url = fetch_latest_version(app, gh_token)
        except Exception as exc:  # noqa: BLE001
            print(f"WARN {name}: failed checking upstream ({exc})", file=sys.stderr)
            errors += 1
            continue

        if is_newer(latest, cur):
            updates += 1
            title, body = format_issue(app, latest, rel_url)
            if args.dry_run:
                print(f"UPDATE {name}: {cur} -> {latest} ({rel_url})")
            elif title in existing_titles or any(
                name in t and latest in t for t in existing_titles
            ):
                print(f"SKIP {name}: issue already open for {latest}")
            else:
                issue = github_request(
                    "POST",
                    f"https://api.github.com/repos/{args.repo}/issues",
                    gh_token,
                    {"title": title, "body": body, "labels": [LABEL_NAME]},
                )
                print(f"OPENED {name}: {cur} -> {latest} -> {issue.get('html_url')}")
        else:
            print(f"OK {name}: {cur} (latest {latest})")

    print(f"Summary: checked={len(apps)} updates={updates} errors={errors}")
    # Do not fail the daily cron when a single upstream site flakes transiently,
    # unless every single app check failed.
    if errors > 0 and errors == len(apps):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
