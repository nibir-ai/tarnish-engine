"""Capture each Phase 1 URL in three views. Keep raw network logs under target/."""
import asyncio
from datetime import datetime, timezone
from importlib.metadata import version
import json
import os
from pathlib import Path
import shutil
import subprocess
import time

from playwright.async_api import async_playwright, TimeoutError as PlaywrightTimeout

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/debug/tarnish"
WIDTH, HEIGHT = 1100, 790
SITES = (
    "crates.io/",
    "docs.rs/",
    "en.wikipedia.org/wiki/Rust_(programming_language)",
    "example.com/",
    "github.com/rust-lang/rust",
    "news.ycombinator.com/",
    "www.bbc.com/",
    "www.google.com/",
    "www.mozilla.org/en-US/",
    "www.rust-lang.org/",
    "www.wikipedia.org/",
    "www.youtube.com/",
)


async def chromium_page(browser, scripts):
    context = await browser.new_context(
        java_script_enabled=scripts, device_scale_factor=1,
        viewport={"width": WIDTH, "height": HEIGHT}, accept_downloads=False,
    )
    page = await context.new_page()
    # Exercise actual script execution before navigating this fresh context.
    await page.goto('data:text/html,<title>off</title><script>document.title="on"</script>')
    if await page.title() != ("on" if scripts else "off"):
        raise RuntimeError("Chromium script setting did not take effect")
    return page


async def capture(browser, domain, out):
    url = "https://" + domain
    name = domain.split("/")[0]
    folder = out / name
    folder.mkdir()
    off, on = await asyncio.gather(*(chromium_page(browser, b) for b in (False, True)))
    started = datetime.now(timezone.utc).isoformat(timespec="milliseconds")
    start = time.monotonic()

    def ms():
        return round((time.monotonic() - start) * 1000)

    async def screenshots():
        await asyncio.gather(
            off.screenshot(path=folder / "chromium-off.png"),
            on.screenshot(path=folder / "chromium-on.png"),
        )
        return ms()

    async def tarnished():
        launched = ms()
        with (folder / "network.json").open("wb") as log:
            process = await asyncio.create_subprocess_exec(
                BINARY, url, "--no-site-workarounds", "--size", f"{WIDTH}x{HEIGHT}",
                "--dump", "--network", "--screenshot", folder / "tarnished.png",
                stdout=asyncio.subprocess.PIPE, stderr=log,
            )
            try:
                # The CLI writes its dump after settling the final frame, before
                # PNG encoding. Trigger both Chromium shots on its first byte.
                first = await asyncio.wait_for(process.stdout.read(1), 90)
                sample = ms()
                end, remaining = await asyncio.gather(screenshots(), process.stdout.read())
                status = await process.wait()
            finally:
                if process.returncode is None:
                    process.kill()
                    await process.wait()
        if status:
            raise RuntimeError(f"{name} failed, see {folder / 'network.json'}")
        (folder / "dump.json").write_bytes(first + remaining)
        info = json.loads(first + remaining)
        if info["scripts_running"] or info["site_workarounds"]:
            raise RuntimeError("Tarnished settings did not take effect")
        network = json.loads((folder / "network.json").read_text())
        return sample, end, dict(start_ms=launched, scripts=info["scripts_running"],
                    workarounds=info["site_workarounds"], complete=network["complete"],
                    failed=network["failed"], blocked=network["blocked"])

    async def navigate(page):
        launched = ms()
        response = await page.goto(url, wait_until="commit", timeout=45000)
        event = "load"
        try:
            await page.wait_for_load_state("load", timeout=15000)
        except PlaywrightTimeout:
            event = "load timeout"
        return dict(start_ms=launched, status=response.status, event=event, ready_ms=ms())

    try:
        (sample, end, tn), nojs, js = await asyncio.gather(
            tarnished(), navigate(off), navigate(on)
        )
        for image in folder.glob("*.png"):
            with image.open("rb") as stream:
                header = stream.read(24)
            if header[16:24] != WIDTH.to_bytes(4, "big") + HEIGHT.to_bytes(4, "big"):
                raise RuntimeError(f"Wrong screenshot dimensions in {image}")
        result = dict(url=url, utc=started, tarnished=tn, chromium_off=nojs, chromium_on=js,
                      screenshot_start_ms=sample, screenshot_end_ms=end)
        (folder / "timing.json").write_text(json.dumps(result, indent=2) + "\n")
        print(name, sample, nojs["status"], js["status"], end, flush=True)
        return result
    finally:
        await asyncio.gather(off.context.close(), on.context.close())


async def main():
    subprocess.run(["cargo", "build", "--locked", "-p", "tarnish"], cwd=ROOT, check=True)
    out = ROOT / "target" / ("live-" + datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S"))
    out.mkdir()
    print(out, flush=True)
    async with async_playwright() as playwright:
        browser = await playwright.chromium.launch(
            executable_path=shutil.which(os.environ.get("CHROMIUM", "chromium")),
            chromium_sandbox=True, headless=True,
        )
        report = dict(chromium=browser.version, playwright=version("playwright"),
                      viewport=[WIDTH, HEIGHT], sites=[])
        for domain in SITES:
            report["sites"].append(await capture(browser, domain, out))
            (out / "timing.json").write_text(json.dumps(report, indent=2) + "\n")
        await browser.close()
    shutil.copyfile(ROOT / "tests/phase-2/sites/index.html", out / "index.html")


if __name__ == "__main__":
    asyncio.run(main())
