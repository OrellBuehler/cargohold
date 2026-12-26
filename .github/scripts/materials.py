#!/usr/bin/env -S python3 -B
import json
import sys
import tomllib
from pathlib import Path
from urllib.parse import quote

from dependencies import LIST, TARGETS, compiled, package_has_unsafe, read_list, shipped

NOT_RELEASED = {"cargohold-storage-check", "cargohold-testapps", "ecommerce", "website"}
PANEL = Path("packages/panel/node_modules")
TEXTS = ("licen", "copying", "notice", "unlicense")


def texts(folder):
    return [
        file.read_text(errors="replace").strip()
        for file in sorted(folder.iterdir())
        if file.is_file() and file.name.lower().startswith(TEXTS)
    ]


def license_of(package):
    if package["license"]:
        return [{"expression": package["license"].replace("/", " OR ")}]
    return [{"license": {"name": f"see {package['license_file']}"}}]


def rust():
    built = compiled()
    checksums = {
        (package["name"], package["version"]): package.get("checksum")
        for package in tomllib.loads(Path("Cargo.lock").read_text())["package"]
    }
    reasons = read_list(LIST.read_text())
    packages = {
        package["id"]: package
        for target in TARGETS
        for package in shipped(target, built, NOT_RELEASED)
    }
    for package in packages.values():
        name, version = package["name"], package["version"]
        component = {
            "type": "library",
            "name": name,
            "version": version,
            "purl": f"pkg:cargo/{name}@{version}",
            "licenses": license_of(package),
        }
        if checksum := checksums.get((name, version)):
            component["hashes"] = [{"alg": "SHA-256", "content": checksum}]
        if package_has_unsafe(package):
            component["properties"] = [
                {"name": "cargohold:unsafe", "value": reasons.get(name, "")}
            ]
        yield component, texts(Path(package["manifest_path"]).parent)


def javascript():
    for file in PANEL.rglob("package.json"):
        folder = file.parent
        parts = file.parts
        depth = 2 if folder.parent.name.startswith("@") else 1
        if parts[-depth - 2] != "node_modules" or folder.is_symlink():
            continue
        package = json.loads(file.read_text())
        name, version = package["name"], package["version"]
        old = [licence["type"] for licence in package.get("licenses", [])]
        yield {
            "type": "library",
            "name": name,
            "version": version,
            "purl": f"pkg:npm/{quote(name, safe='/')}@{version}",
            "licenses": [{"license": {"name": package.get("license") or " OR ".join(old)}}],
        }, texts(folder)


def main(out):
    version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    found = {}
    for component, files in [*rust(), *javascript()]:
        found.setdefault(component["purl"], (component, files))
    found = [found[purl] for purl in sorted(found)]
    out.mkdir(parents=True, exist_ok=True)
    document = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {
            "component": {"type": "application", "name": "cargohold", "version": version}
        },
        "components": [component for component, _ in found],
    }
    (out / "dependencies.cdx.json").write_text(json.dumps(document, indent=2) + "\n")

    users = {}
    for component, files in found:
        if not files:
            [licence] = component["licenses"]
            named = licence.get("expression") or licence["license"]["name"]
            files = [f"Licence: {named}. The package has no text of it."]
        for text in files:
            users.setdefault(text, []).append(f"{component['name']} {component['version']}")
    sections = [", ".join(names) + "\n\n" + text for text, names in users.items()]
    (out / "THIRD-PARTY-LICENSES.txt").write_text(f"\n\n{'=' * 80}\n\n".join(sections) + "\n")

    print(f"{len(found)} dependencies")
    return 0


if __name__ == "__main__":
    sys.exit(main(Path(sys.argv[1])))
