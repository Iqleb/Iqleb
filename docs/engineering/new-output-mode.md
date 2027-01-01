# New-output permission mode

This page describes the Unix permission mode that Iqleb gives to an output file, and how it learns that mode. On Windows, Iqleb sets no permission mode.

| Output | Mode |
|---|---|
| A new file | The mode a new file would get in that folder: `0666` minus the umask, adjusted by any default ACL or inherited group of the folder |
| A replacement of an existing regular file | The mode of the file it replaces |

The hidden staging file is owner-only (`0600`). It receives the final mode only when the finished output is published.

## Unusual umasks

The umask never stops a conversion.

- A umask that clears the owner-write bit (`0222`, `0777`) would leave a staging file read-only for the writers that open it again by path. Each staging file is therefore set to `0600` on its open descriptor right after it is created.
- For the same reason, the private document staging folder and the output folders Iqleb creates get at least owner `rwx`.
- The finished output still gets the umask-filtered mode, for example `0444` under `umask 0222`.

## How the mode is learned

The mode cannot be computed from the umask alone, because a default ACL or a setgid folder changes it. The program also does not read the umask, because that would need `unsafe` code or a new dependency.

Instead, Iqleb creates one probe file beside the staging file, reads its mode and deletes it. The probe is named `<stem>f.iqleb-tmp` and is requested as `0666`.

- The mode is remembered per output folder for the life of the process. The first output in a folder probes, and later outputs in that folder look the mode up. Two threads that reach a new folder together may both probe once.
- A failed probe is not remembered.
- The cache holds at most 1,024 folders and is cleared when full. An entry is a `PathBuf` key plus a `u32` value, about 32 bytes of map slot plus the folder path (typically 50 to 150 bytes), so the cache stays below about 200 KB.

Without the cache, a batch of many tiny files would pay one extra create and unlink per output.

### Probes and interrupts

The probe runs outside the process-wide mutex of the claim registry, so that `--jobs` can overlap probes. The mutex only counts the probes in flight.

On an interrupt, the sweep (`remove_live_claims`) waits up to two seconds for a running probe to delete its file before the process exits. An interrupted run therefore leaves no `*.iqleb-tmp` file, unless a probe takes longer than that. The process then exits without waiting further, and the probe file can remain.

## Limits

The remembered mode goes stale if one of these changes while the process runs:

- the umask
- the folder's default ACL
- the process working directory, for a relative output folder

The command line and the desktop app set none of these after start-up.

## Measurements

The input is 4,000 three-line CSV files, converted with `--output-dir out`. The values are seconds: the median of 5 alternating runs of release builds on 4 CPUs, with ext4 on virtio.

| Setting | No probe | Probe for every output, under the registry mutex | Probe once per folder |
|---|---|---|---|
| ext4, `--jobs 1` | 5.26 | 6.64 | 5.22 |
| ext4, `--jobs 4` | 4.14 | 6.50 | 4.31 |
| tmpfs, `--jobs 1` | 1.66 | 1.89 | 1.77 |
| tmpfs, `--jobs 4` | 0.56 | 0.68 | 0.59 |

System calls per output, from `strace -f -c` over 200 inputs with `--jobs 1`:

| Call | No probe | Probe for every output | Probe once per folder |
|---|---:|---:|---:|
| `openat(O_CREAT)` | 3 | 4 | 3 |
| `unlink` | 1 | 2 | 1 |
| `fchmod` | 0 | 1 | 1 |

With one probe per folder, the whole run adds a single probe to these counts. The counts leave out the `fchmod` that sets each new staging file to `0600`.

## Implementation

- `probe_mode`, `creation_mode` and `keep_permissions` are in `core/src/claim/permissions.rs`.
- `core/src/claim/probe_tests.rs` covers the cache, the probe and the interrupt sweep.
- `cli/tests/staging_mode.rs` and `cli/tests/umask_any.rs` cover the staging mode, the final mode and unusual umasks.
