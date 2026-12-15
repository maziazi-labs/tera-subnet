# packages

Distribution recipes, not libraries:

- the sidecar wheel (`tera_sidecar-<version>-py3-none-any.whl`);
- the assembly of the three release tarballs (`tera-validator`, `tera-miner`, `tera-finops`) with
  their SHA-256 files.

Versions come from release-please and the repository version (V-1, V-12). CM-22 writes these recipes.

## The scripts

| Script | What it does |
| --- | --- |
| `build-release-assets.sh` | packs the three binaries of `x86_64-unknown-linux-gnu` into the tarballs of V-12, adds `lock.json` to the tarball of the validator, and writes the `.sha256` file of every asset |
| `build-wheel.sh` | builds the wheel of the sidecar with `uv` and writes its `.sha256` file |
| `sandbox-images.sh` | builds the image of one dataset family for `linux/amd64` (`--platform` changes it, for a local check on an `arm64` host), pushes it by digest, and proves that the image is deterministic |
| `determinism/<family>.sql` | the probe query of a family: the plan whose buffers two containers of the same image must share |

The pipeline calls the three scripts in the jobs `release-assets` and `images` of
`.github/workflows/pipeline.yml`, and the workflow `sandbox-images.yml` calls
`sandbox-images.sh` once per family.

The scripts are written for `bash` and `jq`; they never name a file after the version of the
repository, because release-please owns that version (V-3).
