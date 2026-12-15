#!/usr/bin/env python3
"""guide.py build|tidy|check: the user guide's website, in English and in French.

The French guide (docs/guide/fr/) has the English one's pages, under the same names, and
shares its images, its theme and docs/book.toml.

- build: both books, the English one in docs/book/, the French one in docs/book/fr/.
- tidy: gives each French heading the id of the English one, `## Titre {#title}`, so a link
  to a section is the same in both languages, and puts the no-break spaces of French
  typography (`Voici :`, `Pourquoi ?`). Run it after editing a French page.
- check: the French pages say what the English ones do: the same headings, code, commands,
  links, images and tables. Prose isn't compared. Fails on the first difference of a page.
"""

import collections
import os
import re
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ENGLISH = f"{REPO}/docs/guide"
FRENCH = f"{ENGLISH}/fr"
# what differs from docs/book.toml
FRENCH_BOOK = {
    "MDBOOK_BOOK__SRC": "guide/fr",
    "MDBOOK_BOOK__LANGUAGE": "fr",
    "MDBOOK_BOOK__DESCRIPTION": "Un terminal série pour la console : le guide utilisateur",
    "MDBOOK_BUILD__BUILD_DIR": "book/fr",
    "MDBOOK_OUTPUT__HTML__SITE_URL": "/maxicom/fr/",
}
HEADING = re.compile(r"^(#{1,6}) (.*?)(?: \{#([^}]+)\})?$")


def pages():
    return sorted(f for f in os.listdir(ENGLISH) if f.endswith(".md"))


def split(text):
    """`text`'s lines out of the code blocks, and the code blocks, each a list of lines"""
    prose, blocks, fence = [], [], None
    for line in text.split("\n"):
        mark = re.match(r"^\s*(`{3,})", line)
        if fence is None and mark:
            fence = mark.group(1)
            blocks.append([line.strip()])
        elif fence is not None:
            if line.strip() == fence:
                fence = None
            else:
                blocks[-1].append(line)
        else:
            prose.append(line)
    return prose, blocks


def slug(title):
    """The id mdBook gives a heading"""
    title = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", title)
    kept = (c for c in title.strip().lower() if c.isalnum() or c in "_- ")
    return "".join(kept).replace(" ", "-")


def headings(text):
    """Each heading's level, title and id"""
    found, seen = [], collections.Counter()
    for line in split(text)[0]:
        match = HEADING.match(line)
        if not match:
            continue
        level, title, given = match.groups()
        name = given or slug(title)
        count = seen[name]
        seen[name] += 1
        found.append((len(level), title, name if count == 0 else f"{name}-{count}"))
    return found


def no_break(line):
    """A prose line with the no-break spaces of French typography, its inline code left alone"""
    if line.lstrip().startswith("<"):
        return line
    pieces = re.split(r"(`+[^`]*`+)", line)
    for at in range(0, len(pieces), 2):
        piece = re.sub(r" (?=[:;?!»%](?:\W|$))", "\u00a0", pieces[at])
        piece = re.sub(r"« ", "«\u00a0", piece)
        pieces[at] = re.sub(r"(?<=\d) (?=\d{3}(?!\d))", "\u00a0", piece)
    return "".join(pieces)


def tidy():
    for page in pages():
        path = f"{FRENCH}/{page}"
        if page == "SUMMARY.md" or not os.path.exists(path):
            continue
        english = headings(open(f"{ENGLISH}/{page}").read())
        text = open(path).read()
        if len(english) != len(headings(text)):
            sys.exit(f"{page}: {len(headings(text))} headings, {len(english)} in English")
        names = iter(english)
        lines, fence = [], False
        for line in text.split("\n"):
            if re.match(r"^\s*```", line):
                fence = not fence
            match = None if fence else HEADING.match(line)
            if match:
                line = f"{match.group(1)} {match.group(2)} {{#{next(names)[2]}}}"
            lines.append(line if fence else no_break(line))
        open(path, "w").write("\n".join(lines))


def code(block):
    """A code block without its comments, which are translated"""
    return [re.sub(r"(^|\s+)(#|//)(\s.*)?$", "", line).rstrip() for line in block]


def content(text):
    """What both languages share, by kind"""
    prose, blocks = split(text)
    joined = "\n".join(prose)
    links = re.findall(r"\]\(([^)\s]+)\)", joined) + re.findall(r'(?:src|href|poster)="([^"]+)"', joined)
    spans = re.findall(r"(?<!`)(`+)(?!`)(.+?)(?<!`)\1(?!`)", joined, flags=re.S)
    return {
        "headings": [(level, name) for level, _, name in headings(text)],
        "code blocks": [code(block) for block in blocks],
        "links": collections.Counter(re.sub(r"^\.\./images/", "images/", link) for link in links),
        "inline code": collections.Counter(re.sub(r"\s+", " ", s.strip()) for _, s in spans),
        "table rows": sum(line.lstrip().startswith("|") for line in prose),
    }


def difference(kind, english, french):
    if isinstance(english, collections.Counter):
        return f"missing {dict(english - french)}, added {dict(french - english)}"
    if isinstance(english, list):
        for at, (left, right) in enumerate(zip(english, french)):
            if left != right:
                return f"number {at + 1}: {left} in English, {right} in French"
        return f"{len(english)} in English, {len(french)} in French"
    return f"{english} in English, {french} in French"


def check():
    failed = False
    for page in pages():
        path = f"{FRENCH}/{page}"
        if not os.path.exists(path):
            print(f"{page}: no French page")
            failed = True
            continue
        if page in ("SUMMARY.md", "changelog.md"):
            continue
        english, french = (content(open(p).read()) for p in (f"{ENGLISH}/{page}", path))
        for kind in english:
            if english[kind] != french[kind]:
                print(f"{page}: {kind}: {difference(kind, english[kind], french[kind])}")
                failed = True
    listed = [re.findall(r"\(([^)]+\.md)\)", open(f"{d}/SUMMARY.md").read())
              for d in (ENGLISH, FRENCH)]
    if listed[0] != listed[1]:
        print("SUMMARY.md: not the same pages in the same order")
        failed = True
    sys.exit(1 if failed else 0)


def build():
    # the English book first: mdBook empties docs/book/
    for extra in ({}, FRENCH_BOOK):
        subprocess.run(["mdbook", "build", "docs"], cwd=REPO, env={**os.environ, **extra},
                       check=True)


if __name__ == "__main__":
    actions = {"build": build, "tidy": tidy, "check": check}
    if len(sys.argv) != 2 or sys.argv[1] not in actions:
        sys.exit(__doc__)
    actions[sys.argv[1]]()
