#!/usr/bin/env python3
"""Build and compare reference/candidate compact inference over pinned weights."""

import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CA = ROOT / "vendor-src/compact-audio"


def build(out, candidate):
    k = CA / "kernels"
    sources = [str(CA / f"graph/{n}.c") for n in ("enc", "erb_dec", "df_dec")]
    sources += [str(k / "einsum.c"), str(k / "simd.c")]
    if candidate == "single":
        # Only the output is written. Check that the generated graph always
        # assigns it a distinct array before enabling the restrict contract.
        for graph in sources[:3]:
            text = Path(graph).read_text()
            lines = [line for line in text.splitlines() if line.startswith("conv(")]
            if "union " in text or not lines:
                raise ValueError(graph)
            for line in lines:
                fields = line.split(",")
                target = fields[-2]
                if (
                    not re.fullmatch(r"s->v\d+_0", target)
                    or line.count(target) != 1
                    or "float " + target[3:] + "[" not in text
                ):
                    raise ValueError(line)
        original = (k / "conv-depthwise.c").read_text()
        if original.count("float *y,const int *d") != 1:
            raise ValueError("unexpected convolution signature")
        specialized = out.with_suffix(".c")
        specialized.write_text(
            original.replace("float *y,const int *d", "float * restrict y,const int *d")
        )
        sources.append(str(specialized))
    elif candidate:
        sources += [
            str(ROOT / "research/native-audio/conv-candidate.c"),
            str(ROOT / "research/inference-lab/dispatch.c"),
        ]
    else:
        sources += [str(k / "conv-depthwise.c")]
    subprocess.run(
        [
            "cc",
            "-shared",
            "-fPIC",
            "-O3",
            "-ffp-contract=off",
            "-o",
            str(out),
            *sources,
            "-lm",
        ],
        check=True,
    )


def main():
    with tempfile.TemporaryDirectory(prefix="compact-eval-") as td:
        td = Path(td)
        ref, cand, driver = td / "reference.so", td / "candidate.so", td / "driver"
        build(ref, False)
        build(cand, True)
        subprocess.run(
            [
                "cc",
                "-O2",
                "-o",
                str(driver),
                str(ROOT / "research/inference-lab/driver.c"),
                "-ldl",
                "-lm",
            ],
            check=True,
        )
        subprocess.run(
            [str(driver), str(ref), str(cand), str(CA / "weights")], check=True
        )
        print(
            f"shared library bytes: reference={ref.stat().st_size}, candidate={cand.stat().st_size}, delta={cand.stat().st_size - ref.stat().st_size}"
        )
        single = td / "single.so"
        build(single, "single")
        print("Single kernel, distinct output buffers", flush=True)
        subprocess.run(
            [str(driver), str(ref), str(single), str(CA / "weights")], check=True
        )
        print(
            f"single kernel bytes={single.stat().st_size}, delta={single.stat().st_size - ref.stat().st_size}"
        )
        names = ("enc", "erb_dec", "df_dec")
        print(
            "pinned weight bytes:",
            ", ".join(
                f"{n}={(CA / 'weights' / f'{n}.bin').stat().st_size}" for n in names
            ),
            "total=",
            sum((CA / "weights" / f"{n}.bin").stat().st_size for n in names),
        )


if __name__ == "__main__":
    main()
