#!/usr/bin/env python3
"""Reproducible benchmark for git-obit.

Clones the benchmark repositories at pinned commits (once), then runs a git-obit binary
against each of them and reports wall time, CPU time and peak memory (max RSS of the child).

    python3 scripts/bench.py --binary target/release/git-obit --repos-dir /tmp/obit-bench
    python3 scripts/bench.py --binary ./old-git-obit --runs 3 --repo hugo
    python3 scripts/bench.py --binary target/release/git-obit --cache cold   # empty cache each run
    python3 scripts/bench.py --binary target/release/git-obit --cache warm   # one priming run first

Only the standard library is used. Linux and macOS (ru_maxrss is KiB on Linux, bytes on macOS).
`--cache` is ignored by binaries that have no persistent cache (0.1.0): they are always cold.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time

# Pinned so that runs on different days are comparable.
REPOSITORIES = {
    "ripgrep": ("https://github.com/BurntSushi/ripgrep", "3e85c6c"),
    "hugo": ("https://github.com/gohugoio/hugo", "154f96b6d"),
}

# The whole history is replayed whatever is printed; JSON avoids terminal-width effects.
ARGUMENTS = ["--format", "json", "-n", "1"]


def ensure_clone(repos_dir, name):
    url, commit = REPOSITORIES[name]
    path = os.path.join(repos_dir, name)
    if not os.path.isdir(path):
        subprocess.run(["git", "clone", "--quiet", url, path], check=True)
    subprocess.run(["git", "-C", path, "checkout", "--quiet", "--detach", commit], check=True)
    count = subprocess.run(
        ["git", "-C", path, "rev-list", "--first-parent", "--count", "HEAD"],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    return path, int(count)


def run_once(binary, repo, extra_env, extra_args):
    env = dict(os.environ)
    env.update(extra_env)
    start = time.perf_counter()
    proc = subprocess.Popen(
        [binary, "-C", repo, *ARGUMENTS, *extra_args],
        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, env=env,
    )
    stderr = proc.stderr.read()
    # wait4 gives the resource usage of exactly this child, not of all children so far.
    _, status, usage = os.wait4(proc.pid, 0)
    wall = time.perf_counter() - start
    if os.waitstatus_to_exitcode(status) != 0:
        sys.exit(f"{binary} failed on {repo}:\n{stderr.decode(errors='replace')}")
    return wall, usage.ru_utime + usage.ru_stime, usage.ru_maxrss


def max_rss_mib(raw):
    return raw / (1024 * 1024) if sys.platform == "darwin" else raw / 1024


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--repos-dir", default=os.path.join(tempfile.gettempdir(), "git-obit-bench"))
    parser.add_argument("--repo", action="append", choices=sorted(REPOSITORIES))
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--cache", choices=["cold", "warm", "off"], default="cold",
                        help="cold: empty cache dir per run; warm: primed cache; off: --no-cache")
    parser.add_argument("--threads", type=int, help="RAYON_NUM_THREADS")
    parser.add_argument("extra", nargs="*", help="extra git-obit arguments (after --)")
    args = parser.parse_args()

    binary = os.path.abspath(args.binary)
    os.makedirs(args.repos_dir, exist_ok=True)
    print(f"binary: {binary}")
    print(f"cpus: {os.cpu_count()}  threads: {args.threads or 'all'}  cache: {args.cache}  runs: {args.runs}")
    print(f"{'repo':<10}{'commits':>9}{'wall s':>10}{'min s':>8}{'cpu s':>9}{'peak MiB':>10}")

    for name in args.repo or sorted(REPOSITORIES, reverse=True):
        repo, commits = ensure_clone(args.repos_dir, name)
        results = []
        cache_root = tempfile.mkdtemp(prefix="git-obit-cache-")
        try:
            env = {"GIT_OBIT_CACHE_DIR": cache_root}
            if args.threads:
                env["RAYON_NUM_THREADS"] = str(args.threads)
            extra = list(args.extra)
            if args.cache == "off":
                extra.append("--no-cache")
            if args.cache == "warm":
                run_once(binary, repo, env, extra)
            for _ in range(args.runs):
                if args.cache == "cold":
                    shutil.rmtree(cache_root, ignore_errors=True)
                    os.makedirs(cache_root)
                results.append(run_once(binary, repo, env, extra))
        finally:
            shutil.rmtree(cache_root, ignore_errors=True)
        walls = sorted(r[0] for r in results)
        median_wall = walls[len(walls) // 2]
        cpu = sorted(r[1] for r in results)[len(results) // 2]
        peak = max(max_rss_mib(r[2]) for r in results)
        print(f"{name:<10}{commits:>9}{median_wall:>10.2f}{walls[0]:>8.2f}{cpu:>9.1f}{peak:>10.0f}")


if __name__ == "__main__":
    main()
