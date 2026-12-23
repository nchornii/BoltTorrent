"""Issues and pull requests of BoltTorrent on GitHub, from the side of whoever works on them.

Every step marks the task on GitHub, so the person who reported it can see where it stands. It acts through
`gh` as the maintainer's account. Each note to a person is written for that task alone (what we understood,
what we will change, what they will see): there are no ready-made texts. Before posting, a note must pass the
unslop lint (`UNSLOP_LINT`, or ~/.claude/skills/unslop/scripts/lint.py) and must not look like a note posted
before; each step posts at most one note per task.

    py -3.12 -I -X utf8 tools/github_tasks.py list                            # what is open, its status, its branch
    py -3.12 -I -X utf8 tools/github_tasks.py take 12 --note-file n12.md      # start on #12: In progress, milestone
    py -3.12 -I -X utf8 tools/github_tasks.py take 5 --note-file pr5.md       # a pull request: also fetched into pr/5
    py -3.12 -I -X utf8 tools/github_tasks.py ready 12 --note-file r12.md     # done in the code: In review
    py -3.12 -I -X utf8 tools/github_tasks.py label 12 --add "area: window"   # its labels: read from the form, plus yours
    py -3.12 -I -X utf8 tools/github_tasks.py labels                          # GitHub's labels as LABELS below has them
    py -3.12 -I -X utf8 tools/github_tasks.py trailers                        # Fixes/Co-authored-by of the release commit
    py -3.12 -I -X utf8 tools/github_tasks.py released 2.5.0 --notes n.json   # after Publish: {"12": "…{url}…", "5": "…"}

Statuses as BoltTorrent uses them: Backlog (nobody has started), In progress (someone works on it),
In review (done in the code, waits for a release), Done (the release with it is out).
Labels say what kind of task it is, which part of the app and which system (LABELS). The workflow "Labels" runs `label` on
every new issue and pull request, and `take` does it again for one that came without the form.
`--note TEXT` instead of a file; `--quiet` (take, ready, released) marks without a note, which is the owner's rule since
2026-12-22; `--dry-run` changes nothing and still checks notes.
"""
import argparse
import difflib
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import quote

REPO = "Piwqust/BoltTorrent"
MAINTAINER = "Piwqust"
MILESTONE = "Next release"
ROOT = Path(__file__).resolve().parent.parent
RELEASE_SUBJECT = re.compile(r"^BoltTorrent (\d+\.\d+\.\d+)$")
MIN_WORDS = 12          # a note says something about this task, not just "Thanks!"
ALIKE = 0.75            # a note this close to an earlier one is a template: write it again
DRY = False
SOURCE = "main"

# Every label of the repository: its colour and what it means. `labels` gives them to GitHub.
LABELS = {
    # what kind of task: one each
    "bug": ("d73a4a", "Something is broken or does not do what it says"),
    "enhancement": ("a2eeef", "Something new, or something that could work better"),
    "translation": ("0e8a16", "A text is wrong or cut off, or another language"),
    "documentation": ("0075ca", "The README, the guides, the release pages"),
    # which part of the app: one or two
    "area: window": ("c5def5", "Lists, menus, dialogs and settings, in both looks"),
    "area: downloads": ("c5def5", "Adding torrents, RSS, search, folders, files, categories"),
    "area: checking": ("c5def5", "Checking files, starting up, saved progress"),
    "area: network": ("c5def5", "Trackers, peers, speed, limits, VPN"),
    "area: import": ("c5def5", "Bringing torrents over from another client"),
    "area: web": ("c5def5", "The Web UI, the Web API, remote control, running as a server"),
    "area: install": ("c5def5", "Installing, updating, the downloads on the release page"),
    # which system, when it is about one
    "windows": ("d4c5f9", "Seen on Windows, or for Windows only"),
    "macos": ("d4c5f9", "Seen on macOS, or for macOS only"),
    "linux": ("d4c5f9", "Seen on Linux, or for Linux only"),
    "accessibility": ("d4c5f9", "Screen readers, keyboard, contrast, text size"),
    # what it waits for, or why it is closed
    "needs info": ("fbca04", "Waits for an answer from the person who opened it"),
    "help wanted": ("008672", "Free to take: say in a comment that you start"),
    "good first issue": ("7057ff", "Small, and a good way into the code"),
    "duplicate": ("cfd3d7", "There is an issue or a pull request about it already"),
    "wontfix": ("ffffff", "Not planned; the reason is in the comments"),
    "invalid": ("ffffff", "Not about BoltTorrent"),
}
KINDS = ("bug", "enhancement", "translation", "documentation")
RENAMED = {"question": "needs info"}    # an old label keeps its issues under the new name

# What the forms in .github/ISSUE_TEMPLATE ask, and the label an answer means. An issue sent through the API has the
# headings of the form but not its labels, so the headings tell the kind.
HEADINGS = {"What happened": "bug", "What are you trying to do?": "enhancement",
            "What it says now, and what it should say": "translation"}
ANSWERS = {
    "Which part of BoltTorrent": {
        "The window (lists, menus, dialogs, settings)": "area: window",
        "Adding torrents, RSS, search, folders, files, categories": "area: downloads",
        "Checking files and starting up": "area: checking",
        "Trackers, peers, speed, VPN": "area: network",
        "Import from another client": "area: import",
        "Web UI, Web API, remote control": "area: web",
        "Installing and updating": "area: install"},
    "System": {"Windows 11": "windows", "Windows 10": "windows",
               "macOS on Apple silicon": "macos", "macOS on Intel": "macos"},
    "Is it for one system only?": {"Windows": "windows", "macOS": "macos", "Linux": "linux"},
}
# Where a changed file belongs; the first line that matches counts. No label: files every change touches.
FILES = [(re.compile(p), l) for p, l in [
    (r"^CHANGELOG|^Cargo\.|(^|/)(tests|input_tests)/|tests?\.rs$|/demo", None),
    (r"^languages/|^crates/bolttorrent_(lang|words)", "translation"),
    (r"\.md$|^docs/", "documentation"),
    (r"^tools/mac/AppIcon|/assets/brand/|^tools/(brand|icons)/", "area: window"),
    (r"qb_import", "area: import"),
    (r"^crates/bolttorrent_services/src/(webui|remote)|/server\.rs$|/headless\.rs$", "area: web"),
    (r"^crates/bolttorrent_(setup|winint)/|/update/|^tools/(mac/|make-setup|update-test|release)|^\.github/workflows/release",
     "area: install"),
    (r"/(check_queue|checking|trust|load|read_only_check)\.rs$|/initializing", "area: checking"),
    (r"/(adding|category|placing|relocate|moves|drop_files|qb_disk|rss\w*|search|watch|automation)(\.rs|/)|"
     r"^crates/librqbit/src/storage/", "area: downloads"),
    (r"^crates/(dht|dualstack_sockets|i2p_sam|librqbit_lsd|peer_binary_protocol|tracker_comms|upnp)/|^vendor/librqbit-utp/|"
     r"/(adapter|netx|route|i2p|blocklist|tracker_server|speed_rules)\.rs$", "area: network"),
    (r"^crates/bolttorrent(_desktop)?/", "area: window"),
]]
SYSTEM_FILES = {"macos": re.compile(r"^tools/mac/|/mac/|/mac(_\w+)?\.rs$"),
                "windows": re.compile(r"^crates/bolttorrent_(setup|winint)/|/windows(_\w+)?\.rs$|\.ps1$")}


def run(args, data=None, check=True):
    r = subprocess.run(args, input=data, capture_output=True, text=True, encoding="utf-8", cwd=ROOT)
    if check and r.returncode:
        sys.exit(f"{' '.join(args[:4])} failed: {r.stderr.strip()[:400]}")
    return r.stdout


def api(path, method="GET", body=None):
    """gh api; a body goes as JSON on stdin, so texts with quotes and new lines stay as they are."""
    args = ["gh", "api", "-X", method, path]
    if body is not None:
        args += ["--input", "-"]
    if method != "GET" and DRY:
        print(f"   would {method} {path} {json.dumps(body, ensure_ascii=False)[:160] if body else ''}")
        return {}
    out = run(args, json.dumps(body) if body is not None else None)
    return json.loads(out) if out.strip() else {}


def api_list(path):
    sep = "&" if "?" in path else "?"
    items, page = [], 1
    while True:
        chunk = api(f"{path}{sep}per_page=100&page={page}")
        items += chunk
        if len(chunk) < 100:
            return items
        page += 1


def marker(kind):
    return f"<!-- bolttorrent:{kind} -->"


def strip_marker(body):
    return re.sub(r"\s*<!-- bolttorrent:[^>]*-->\s*$", "", body or "").strip()


# ---- the checks every note passes -----------------------------------------------------------------------
_earlier = None


def earlier_notes():
    """Notes the maintainer posted through this script anywhere in the repository."""
    global _earlier
    if _earlier is None:
        _earlier = [(c["html_url"], strip_marker(c["body"])) for c in api_list(f"repos/{REPO}/issues/comments")
                    if c["user"]["login"] == MAINTAINER and "<!-- bolttorrent:" in (c.get("body") or "")]
    return _earlier


def unslop(text):
    lint = Path(os.environ.get("UNSLOP_LINT") or Path.home() / ".claude/skills/unslop/scripts/lint.py")
    if not lint.exists():
        sys.exit(f"the unslop lint is not at {lint}: set UNSLOP_LINT, or pass --no-lint if you write by hand")
    out = subprocess.run([sys.executable, "-I", "-X", "utf8", str(lint), "-"], input=text, capture_output=True,
                         text=True, encoding="utf-8").stdout
    verdict = out.splitlines()[0].rsplit("·", 1)[-1].strip() if out else ""
    return verdict, out


def check_note(text, no_lint):
    words = len(re.findall(r"\w+", text))
    if words < MIN_WORDS:
        sys.exit(f"the note has {words} words: say what you understood and what will change for this person")
    for url, old in earlier_notes():
        if difflib.SequenceMatcher(None, text.lower(), old.lower()).ratio() >= ALIKE:
            sys.exit(f"the note is nearly the same as {url}: write one for this task")
    if not no_lint:
        verdict, out = unslop(text)
        if verdict != "чисто":
            sys.exit(f"the note does not pass the unslop lint ({verdict or 'no answer'}):\n{out}")
        print("   note checked: unslop lint clean, not like any earlier note")


def read_note(a):
    text = a.note if a.note else (Path(a.note_file).read_text(encoding="utf-8") if a.note_file else "")
    text = text.strip()
    if not text and not a.quiet:
        sys.exit("write a note for this task (--note or --note-file), or pass --quiet to mark it without one")
    if text:
        check_note(text, a.no_lint)
    return text


def post(n, kind, text):
    if not text:
        return
    if any(marker(kind) in (c.get("body") or "") for c in api_list(f"repos/{REPO}/issues/{n}/comments")):
        print(f"   a '{kind}' note is there already: nothing posted")
        return
    api(f"repos/{REPO}/issues/{n}/comments", "POST", {"body": f"{text}\n\n{marker(kind)}"})
    if not DRY:
        print(f"   note '{kind}' posted")
    earlier_notes().append(("this run", text))


# ---- GitHub state ---------------------------------------------------------------------------------------
def milestone(create=True):
    for m in api_list(f"repos/{REPO}/milestones?state=open"):
        if m["title"] == MILESTONE:
            return m["number"]
    if not create:
        return None
    m = api(f"repos/{REPO}/milestones", "POST", {
        "title": MILESTONE, "description": "What the next BoltTorrent version brings: issues being worked on and "
                                           "pull requests taken in."})
    return m.get("number")


def status_of(item):
    return (item.get("status") or {}).get("name") or "-"


def set_status(n, name):
    api(f"repos/{REPO}/issues/{n}", "PATCH", {"status": name})
    if not DRY:
        print(f"   status {name}")


def mark_taken(item):
    n = item["number"]
    if MAINTAINER not in {a["login"] for a in item["assignees"]}:
        api(f"repos/{REPO}/issues/{n}/assignees", "POST", {"assignees": [MAINTAINER]})
    m = milestone()
    if (item.get("milestone") or {}).get("number") != m:
        api(f"repos/{REPO}/issues/{n}", "PATCH", {"milestone": m})
    api(f"repos/{REPO}/issues/{n}/reactions", "POST", {"content": "eyes"})
    if not DRY:
        print(f"   assigned {MAINTAINER}, milestone '{MILESTONE}', 👀")


def answers(body):
    """The form's headings with what stands under each."""
    parts = re.split(r"(?m)^### +(.+?)\s*$", (body or "").replace("\r\n", "\n"))
    return {h.strip(): text.strip() for h, text in zip(parts[1::2], parts[2::2])}


def labels_of_issue(item):
    form = answers(item.get("body"))
    found = [l for h in ANSWERS for option, l in ANSWERS[h].items() if option in form.get(h, "")]   # one answer or several
    if not {l["name"] for l in item["labels"]} & set(KINDS):
        found += [kind for h, kind in HEADINGS.items() if h in form or h.rstrip("?") + "?" in form][:1]
    return set(found)


def labels_of_pull(files):
    """The parts of the app that hold a quarter of the changed lines or more; a system, when most lines are its own."""
    lines, systems, total = {}, {}, 0
    for f in files:
        label = next((l for p, l in FILES if p.search(f["filename"])), None)
        if not label:
            continue
        n = max(f["changes"], 1)        # a picture has no lines
        total += n
        lines[label] = lines.get(label, 0) + n
        for system, p in SYSTEM_FILES.items():
            if p.search(f["filename"]):
                systems[system] = systems.get(system, 0) + n
    found = {l for l, n in lines.items() if n * 4 >= total}
    if found != {"documentation"}:      # a kind: only for a change that is nothing else
        found.discard("documentation")
    return found | {s for s, n in systems.items() if n * 2 > total}


def add_labels(item, more=()):
    """Adds what the form or the changed files say, and `more`. Takes nothing away."""
    if "pull_request" in item:
        found = labels_of_pull(api_list(f"repos/{REPO}/pulls/{item['number']}/files"))
    else:
        found = labels_of_issue(item)
    if set(more) & set(KINDS):
        found -= set(KINDS)             # the kind you chose, not the one the form suggests
    new = sorted((found | set(more)) - {l["name"] for l in item["labels"]})
    if new:
        api(f"repos/{REPO}/issues/{item['number']}/labels", "POST", {"labels": new})
    if not DRY:
        print(f"   labels: {', '.join(new) or 'nothing to add'}")


def check_account():
    login = api("user").get("login")
    if login != MAINTAINER:
        sys.exit(f"gh is signed in as {login}, not {MAINTAINER}: these steps speak for the maintainer")


def local_branches():
    return run(["git", "for-each-ref", "--format=%(refname:short)", "refs/heads/issues/", "refs/heads/pr/"],
               check=False).split()


# ---- commands ---------------------------------------------------------------------------------------------
def cmd_list(_):
    branches = local_branches()
    items = api_list(f"repos/{REPO}/issues?state=open")
    for i in sorted(items, key=lambda x: x["number"]):
        n = i["number"]
        mine = [b for b in branches if re.match(rf"^(issues/{n}(-|$)|pr/{n}$)", b)]
        kind = "PR   " if "pull_request" in i else "issue"
        print(f"#{n:<4} {kind} {status_of(i):<12} {(i.get('milestone') or {}).get('title') or '-':<13} "
              f"{','.join(l['name'] for l in i['labels']) or '-':<22} {','.join(mine) or '-':<24} {i['title'][:60]}")


def cmd_label(a):
    unknown = [l for l in a.add if l not in LABELS]
    if unknown:
        sys.exit(f"no such label: {', '.join(unknown)} (LABELS in tools/github_tasks.py has them all)")
    item = api(f"repos/{REPO}/issues/{a.number}")
    print(f"#{a.number} {item['title']}")
    add_labels(item, a.add)


def cmd_labels(_):
    """LABELS to GitHub. First the forms: an answer they no longer offer would silently label nothing."""
    forms = "\n".join(f.read_text(encoding="utf-8") for f in sorted((ROOT / ".github/ISSUE_TEMPLATE").glob("*.yml")))
    options = {h: None for h in HEADINGS} | {h: a for h, a in ANSWERS.items()}
    lost = [h for h in options if f"label: {h}\n" not in forms]
    lost += [o for a in ANSWERS.values() for o in a if not re.search(rf'(- |"){re.escape(o)}("|\n)', forms)]
    lost += [l for line in re.findall(r"(?m)^labels: \[(.*)\]$", forms) for l in re.findall(r'"([^"]+)"', line) if l not in LABELS]
    if lost:
        sys.exit("the forms and this script do not agree about: " + "; ".join(lost))
    check_account()
    there = {l["name"]: l for l in api_list(f"repos/{REPO}/labels")}
    for old, new in RENAMED.items():
        if old in there and new not in there:
            print(f"{old} -> {new}")
            api(f"repos/{REPO}/labels/{old}", "PATCH", {"new_name": new})
            there[new] = there.pop(old)
    for name, (color, text) in LABELS.items():
        has = there.get(name)
        if not has:
            print(f"new: {name}")
            api(f"repos/{REPO}/labels", "POST", {"name": name, "color": color, "description": text})
        elif (has["color"].lower(), has["description"]) != (color, text):
            print(f"changed: {name}")
            api(f"repos/{REPO}/labels/{quote(name)}", "PATCH", {"color": color, "description": text})
    extra = sorted(set(there) - set(LABELS))
    print(f"{len(LABELS)} labels; only on GitHub, left alone: {', '.join(extra) or 'none'}")


def cmd_take(a):
    check_account()
    item = api(f"repos/{REPO}/issues/{a.number}")
    if item.get("state") != "open":
        sys.exit(f"#{a.number} is {item.get('state')}")
    print(f"#{a.number} {item['title']}")
    text = read_note(a)
    mark_taken(item)
    add_labels(item)
    if "pull_request" in item:
        branch = f"pr/{a.number}"
        if DRY:
            print(f"   would fetch the pull request into {branch}")
        else:
            run(["git", "fetch", "--quiet", f"https://github.com/{REPO}.git",
                 f"refs/pull/{a.number}/head:refs/heads/{branch}"])
            print(f"   fetched into {branch}, its authors' commits untouched: work on top of it")
        post(a.number, "take-pr", text)
    else:
        if status_of(item) not in ("In progress", "In review"):
            set_status(a.number, "In progress")
        post(a.number, "take", text)


def cmd_ready(a):
    check_account()
    item = api(f"repos/{REPO}/issues/{a.number}")
    print(f"#{a.number} {item['title']}")
    if "pull_request" in item:
        sys.exit("a pull request stays open until its release: `released` closes it")
    text = read_note(a)
    mark_taken(item)
    set_status(a.number, "In review")
    post(a.number, "ready", text)


def release_commits():
    """Commits of the source branch since the previous release commit ("BoltTorrent X.Y.Z" by tools/release.ps1)."""
    toml = run(["git", "show", f"{SOURCE}:crates/bolttorrent_desktop/Cargo.toml"])
    found = re.search(r'(?m)^version\s*=\s*"([^"]+)"', toml)
    if not found:
        sys.exit("no version in crates/bolttorrent_desktop/Cargo.toml")
    current = found.group(1)
    for line in run(["git", "log", SOURCE, "--format=%H %s"]).splitlines():
        sha, subject = line.split(" ", 1)
        m = RELEASE_SUBJECT.match(subject)
        if m and m.group(1) != current:
            return f"{sha}..{SOURCE}"
    return SOURCE


def cmd_trailers(_):
    lines = []
    m = milestone(create=False)
    if m:
        for i in api_list(f"repos/{REPO}/issues?milestone={m}&state=all"):
            if "pull_request" not in i and status_of(i) == "In review":
                lines.append(f"Fixes #{i['number']}")
    own = {run(["git", "config", "user.email"], check=False).strip().lower()}
    seen, authors = set(), []
    for line in run(["git", "log", release_commits(), "--format=%an\t%ae"]).splitlines():
        name, mail = line.split("\t")
        key = mail.lower()
        if name == MAINTAINER or key in own or key.endswith("@anthropic.com") or key in seen:
            continue
        seen.add(key)
        authors.append(f"Co-authored-by: {name} <{mail}>")
    print("\n".join(sorted(lines, key=lambda s: int(s.split("#")[1])) + authors))


def carried(n):
    """Whether the pull request's own commits are in the release: brought onto SOURCE with their author and subject.
    One that only waits in the milestone (a big one, taken and not joined yet) is not closed with the version."""
    ours = set(run(["git", "log", SOURCE, "--format=%ae\t%s"]).lower().splitlines())
    theirs = [c["commit"] for c in api_list(f"repos/{REPO}/pulls/{n}/commits")]
    return any(f"{c['author']['email']}\t{c['message'].splitlines()[0]}".lower() in ours for c in theirs)


def cmd_released(a):
    check_account()
    tag = f"v{a.version}"
    rel = json.loads(run(["gh", "api", f"repos/{REPO}/releases/tags/{tag}"], check=False) or "{}")
    if not rel.get("html_url") or rel.get("draft"):
        sys.exit(f"{tag} is not published on GitHub yet: press Publish release first")
    url = rel["html_url"]
    m = milestone(create=False)
    if not m:
        sys.exit(f"no open milestone '{MILESTONE}'")
    items = api_list(f"repos/{REPO}/issues?milestone={m}&state=all")
    shipped = [i for i in items if i["state"] == "closed" or
               (carried(i["number"]) if "pull_request" in i else status_of(i) in ("In review", "Done"))]
    left = [i["number"] for i in items if i not in shipped]
    notes = json.loads(Path(a.notes).read_text(encoding="utf-8")) if a.notes else {}
    missing = [i["number"] for i in shipped if not (notes.get(str(i["number"])) or "").strip()]
    if missing and not a.quiet:
        sys.exit(f"write a note for each of {', '.join(f'#{n}' for n in missing)} in --notes ({{\"N\": \"text\"}}; "
                 "{url} becomes the release link), or pass --quiet to close them without one")
    texts = {}
    for i in shipped:
        if i["number"] in missing:
            texts[i["number"]] = ""
            continue
        text = notes[str(i["number"])].replace("{url}", url).replace("{version}", a.version).strip()
        print(f"#{i['number']} {i['title'][:60]}")
        check_note(text, a.no_lint)
        earlier_notes().append(("this run", text))
        texts[i["number"]] = text
    for i in sorted(shipped, key=lambda x: x["number"]):
        n = i["number"]
        print(f"#{n} {'PR ' if 'pull_request' in i else ''}{i['title'][:60]}")
        if "pull_request" in i:
            post(n, f"released-{a.version}", texts[n])
            if i["state"] == "open":
                api(f"repos/{REPO}/pulls/{n}", "PATCH", {"state": "closed"})
                if not DRY:
                    print("   closed")
        else:
            if i["state"] == "open" or status_of(i) != "Done":
                set_status(n, "Done")
            post(n, f"released-{a.version}", texts[n])
    api(f"repos/{REPO}/milestones/{m}", "PATCH", {
        "title": a.version, "state": "closed", "description": f"What BoltTorrent {a.version} brought: {url}"})
    print(f"milestone '{MILESTONE}' {'would become' if DRY else 'is now'} '{a.version}', closed")
    new = milestone()
    for n in left:
        api(f"repos/{REPO}/issues/{n}", "PATCH", {"milestone": new})
    print(f"new '{MILESTONE}'; still in work and moved there: {', '.join(f'#{n}' for n in left) or 'nothing'}")


def main():
    global DRY, SOURCE
    p = argparse.ArgumentParser(description=(__doc__ or "").split("\n\n")[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list")
    for name in ("take", "ready"):
        s = sub.add_parser(name)
        s.add_argument("number", type=int)
        s.add_argument("--note", help="the note to the person, written for this task")
        s.add_argument("--note-file", help="the note in a file (UTF-8)")
        s.add_argument("--quiet", action="store_true", help="mark the task without a note")
        s.add_argument("--no-lint", action="store_true", help="for a note written by hand, without the unslop lint")
        s.add_argument("--dry-run", action="store_true")
    s = sub.add_parser("label")
    s.add_argument("number", type=int)
    s.add_argument("--add", action="append", default=[], metavar="LABEL", help="a label you choose yourself; repeat for more")
    s.add_argument("--dry-run", action="store_true")
    s = sub.add_parser("labels")
    s.add_argument("--dry-run", action="store_true")
    s = sub.add_parser("trailers")
    s.add_argument("--source", default="main", help="the branch the release is made from")
    s = sub.add_parser("released")
    s.add_argument("version")
    s.add_argument("--notes", help='JSON {"12": "note for #12", ...} for every issue and pull request that shipped')
    s.add_argument("--quiet", action="store_true", help="no note where --notes has none")
    s.add_argument("--no-lint", action="store_true")
    s.add_argument("--dry-run", action="store_true")
    a = p.parse_args()
    DRY = getattr(a, "dry_run", False)
    SOURCE = getattr(a, "source", "main")
    {"list": cmd_list, "label": cmd_label, "labels": cmd_labels, "take": cmd_take, "ready": cmd_ready,
     "trailers": cmd_trailers, "released": cmd_released}[a.cmd](a)


if __name__ == "__main__":
    main()
