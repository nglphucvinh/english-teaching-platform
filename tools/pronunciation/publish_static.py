"""Preview or publish the prebuilt demo to a new or explicitly reviewed public Static Space."""

import argparse
import hashlib
from pathlib import Path

from huggingface_hub import CommitOperationAdd, CommitOperationDelete, HfApi

ROOT = Path(__file__).parent / "static"
# Git blob IDs of the unmodified Hugging Face Static HTML welcome page.
STARTER = {
    "index.html": "b0c4b3666032a737f3903db53e6a8a9272483e28",
    "style.css": "114adf441e9032febb46bc056b2a8bb651075f0d",
}
FILES = (
    "README.md",
    "package.json",
    "package-lock.json",
    "build.mjs",
    "src/index.html",
    "src/style.css",
    "src/ui.js",
    "src/controls.js",
    "src/worker.js",
    "src/analysis.js",
)


def sources():
    for name in FILES:
        source = ROOT / name
        if source.resolve() != ROOT.resolve() / name or not source.is_file():
            raise SystemExit(f"Missing or linked source: {name}")
        yield CommitOperationAdd(path_in_repo=name, path_or_fileobj=source.read_bytes())


# Prebuild locally so the public Space needs no hosted build credits.
RUNTIME = {
    "dist/praat/dist/praat.mjs": "0db6834a715f77659170d3fdd199bf84e4e0c6fccdadea1e05d737f9f6b346e3",
    "dist/praat/dist/praat.wasm": "6518345701fe7e8edd23e6c34610a78983712cfe1646be5e8ec5d5ea805534bc",
    "dist/praat/js/classes.mjs": "30c9f4b5e254b37712ef09080b564e403e3e90f3cf50b0f6674815ac6e769b7d",
    "dist/praat/js/praat-wasm.mjs": "ad64196d244d5f0010b2ee179cd006baef383a78b52d1e962be6a67dd056bcdb",
}


def release():
    for item in sources():
        yield item
        if item.path_in_repo.startswith("src/"):
            name = "dist/" + item.path_in_repo.removeprefix("src/")
            if (ROOT / name).read_bytes() != item.path_or_fileobj:
                raise SystemExit(f"Stale build: {name}. Run npm run build in static/.")
            yield CommitOperationAdd(path_in_repo=name, path_or_fileobj=item.path_or_fileobj)
    for name, digest in RUNTIME.items():
        data = (ROOT / name).read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise SystemExit(f"Unexpected runtime file: {name}")
        yield CommitOperationAdd(path_in_repo=name, path_or_fileobj=data)


def publish(api, repo, operations, update_from=None):
    info = api.space_info(repo, files_metadata=True)
    if info.id != repo or info.sdk != "static" or info.private is not False:
        raise SystemExit("Expected the exact ID of a public Static Space.")
    if not info.sha or info.siblings is None:
        raise SystemExit("Cannot verify the target revision.")
    existing = {
        file.rfilename: getattr(file, "blob_id", None)
        for file in info.siblings
        if file.rfilename not in {".gitattributes", "README.md"}
    }
    if update_from:
        if info.sha != update_from or "src/index.html" not in existing:
            raise SystemExit("Expected the reviewed Pause Lab revision.")
        if existing.keys() - {op.path_in_repo for op in operations}:
            raise SystemExit("Unexpected files in the target Space.")
    elif existing:
        if existing != STARTER:
            raise SystemExit("Use a new blank Static Space without existing app files.")
        operations = [*operations, *(CommitOperationDelete(path_in_repo=p) for p in STARTER)]
    return api.create_commit(
        repo_id=repo,
        repo_type="space",
        parent_commit=info.sha,
        operations=operations,
        commit_message="Publish the browser-only synthetic Pause Lab",
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--publish", metavar="OWNER/NAME", help="Publish to this public Static Space"
    )
    parser.add_argument("--update-from", metavar="SHA", help="Update a reviewed Pause Lab revision")
    args = parser.parse_args()
    operations = list(release())
    for operation in operations:
        print(operation.path_in_repo)
    if args.publish:
        hub = HfApi(endpoint="https://huggingface.co", token=True)
        print(publish(hub, args.publish, operations, args.update_from).oid)
    else:
        print("Dry run. No uploads.")
