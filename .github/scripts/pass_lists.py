#!/usr/bin/env -S python3 -B
import subprocess
import sys

FOLDER = "compat/pass/"


def git(*arguments):
    return subprocess.run(["git", *arguments], capture_output=True, text=True, check=True).stdout


def read(revision):
    files = git("ls-tree", "-r", "--name-only", revision, "--", FOLDER).splitlines()
    return {file: git("show", f"{revision}:{file}").splitlines() for file in files if file.endswith(".txt")}


def database(lines):
    first = lines[0] if lines else ""
    return first.partition("database:")[2].strip() if first.startswith("#") and "database:" in first else "postgres"


def find_problems(before, after):
    listed = {}
    comments = []
    problems = []
    for file, lines in after.items():
        tests = [line for line in lines if line.strip() and not line.startswith("#")]
        comments += [line for line in lines if line.startswith("#")]
        listed.setdefault(database(lines), set()).update(tests)
        if tests != sorted(set(tests), key=str.encode):
            problems.append(f"{file} has to be sorted by bytes, each test once")
    for file, lines in before.items():
        for test in lines:
            if not test.strip() or test.startswith("#") or test in listed.get(database(lines), set()):
                continue
            if not any(test in comment and comment.partition(test)[2].strip(" :") for comment in comments):
                problems.append(f'{file} lost "{test}" without a line "# {test}: <reason>"')
    return problems


if __name__ == "__main__":
    found = find_problems(read("HEAD^1"), read("HEAD"))
    print("\n".join(found) or "no test left a pass list without a reason")
    sys.exit(1 if found else 0)
