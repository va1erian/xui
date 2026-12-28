"""Runs the `web` example in a headless Chromium at several display scales.

What the page shows has to be the canvas's own pixels, one for one: anything
stretched or between two pixels is blurred on a fine display.

Needs `pip install playwright`, `playwright install chromium`, and the folder that
the example's `main.rs` says how to make.

usage: python scripts/test_web.py [folder]
"""

import base64
import functools
import http.server
import pathlib
import sys
import threading

from playwright.sync_api import Browser, Page, sync_playwright

ROOT = pathlib.Path(__file__).resolve().parent.parent
FLAGS = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"]
SCALES = [1, 1.25, 1.5, 2, 3]
SIZE = {"width": 701, "height": 443}

# Counts the pixels of canvas `n` that the picture of the page shows otherwise, in
# the upper part, where nothing floats over it. Says its place and size, too.
COMPARE = """async ([picture, n]) => {
  const canvas = document.querySelectorAll("canvas.xui-ui")[n];
  const place = canvas.getBoundingClientRect(), scale = devicePixelRatio;
  const shown = await createImageBitmap(await (await fetch(picture)).blob());
  const [w, h] = [canvas.width, Math.floor(canvas.height * 0.3)];
  const read = (image, x, y) => {
    const context = new OffscreenCanvas(w, h).getContext("2d");
    context.drawImage(image, -x, -y);
    return context.getImageData(0, 0, w, h).data;
  };
  const a = read(canvas, 0, 0);
  const b = read(shown, Math.round(place.x * scale), Math.round(place.y * scale));
  let different = 0;
  for (let i = 0; i < a.length; i += 4)
    if (Math.abs(a[i] - b[i]) + Math.abs(a[i + 1] - b[i + 1]) > 6) different++;
  return [different, canvas.width / scale, canvas.height / scale, scale];
}"""

# The size of the app's own canvas, and that at which it is shown.
SURFACE = """() => {
  const canvas = document.querySelector("canvas[data-raw-handle]");
  const place = canvas.getBoundingClientRect();
  return [canvas.width, canvas.height,
    Math.round(place.width * devicePixelRatio), Math.round(place.height * devicePixelRatio)];
}"""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_: object) -> None:
        pass


def sharp(page: Page, picture: bytes, window: int, size: tuple[float, float]) -> None:
    """Checks that window `window` is `size` large, and shown pixel for pixel."""
    data = "data:image/png;base64," + base64.b64encode(picture).decode()
    different, width, height, scale = page.evaluate(COMPARE, [data, window])
    assert different == 0, f"{different} pixels of window {window} are blurred at {scale}"
    near = abs(width - size[0]) <= 1.5 and abs(height - size[1]) <= 1.5
    assert near, f"window {window} is {width} by {height} at {scale}, not {size}"


def surface_fits(page: Page) -> None:
    width, height, shown_width, shown_height = page.evaluate(SURFACE)
    assert (width, height) == (shown_width, shown_height), "the app's canvas is stretched"
    scale = page.evaluate("devicePixelRatio")
    assert abs(width - 320 * scale) <= 1, f"the app's canvas is {width} wide at {scale}"


def open_page(browser: Browser, url: str, problems: list[str], **options: object) -> Page:
    page = browser.new_page(**options)
    page.on("pageerror", lambda error: problems.append(str(error)))
    page.on("console", lambda m: problems.append(m.text) if m.type == "error" else None)
    page.goto(url)
    page.wait_for_selector("canvas[data-raw-handle]")
    page.wait_for_timeout(300)
    return page


def use(page: Page) -> None:
    """Types, chooses, and opens and moves a window."""
    main = (page.evaluate("innerWidth"), page.evaluate("innerHeight"))
    sharp(page, page.screenshot(), 0, main)
    before = page.screenshot()
    page.keyboard.type("h\u00e9{x")
    page.wait_for_timeout(100)
    assert page.screenshot() != before, "typing does nothing"
    # The list hides the app's canvas only while it lies over it.
    page.mouse.click(80, 108)
    page.wait_for_timeout(150)
    page.keyboard.press("ArrowDown")
    page.keyboard.press("Enter")
    page.wait_for_timeout(100)
    sharp(page, page.screenshot(), 0, main)
    page.mouse.click(80, 150)
    page.wait_for_selector(".xui-float")
    page.wait_for_timeout(150)
    sharp(page, page.screenshot(), 1, (300, 160))
    # To a place between two pixels of any display.
    page.mouse.move(150, 95)
    page.mouse.down()
    page.mouse.move(440.37, 243.71)
    page.mouse.up()
    page.wait_for_timeout(150)
    sharp(page, page.screenshot(), 1, (300, 160))
    surface_fits(page)


def change_scale(page: Page) -> None:
    """Zooms the open page. Its size is a whole number of pixels at each scale: the
    browser itself blurs a page that ends within one."""
    session = page.context.new_cdp_session(page)
    size = {"width": 704, "height": 444}
    for scale in [2, 1, 3, 1.5, 1]:
        session.send("Emulation.setDeviceMetricsOverride",
                     {**size, "deviceScaleFactor": scale, "mobile": False})
        # A headless browser draws, and notices, only when it is asked to.
        page.mouse.move(300, 20)
        session.send("Page.captureScreenshot")
        page.wait_for_timeout(400)
        picture = base64.b64decode(session.send("Page.captureScreenshot")["data"])
        sharp(page, picture, 0, (size["width"], size["height"]))
        surface_fits(page)


def main() -> None:
    folder = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/web"
    handler = functools.partial(Quiet, directory=str(folder))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}/"
    problems: list[str] = []
    with sync_playwright() as playwright:
        chromium = playwright.chromium
        for scale in SCALES:
            window = f"--window-size={SIZE['width']},{SIZE['height']}"
            # The scale of the display itself: an emulated one is not told to the page
            # in the same ways.
            flags = [*FLAGS, window, f"--force-device-scale-factor={scale}"]
            browser = chromium.launch(args=flags)
            page = open_page(browser, url, problems, no_viewport=True)
            assert page.evaluate("devicePixelRatio") == scale
            use(page)
            browser.close()
            print(f"at {scale}: sharp")
        browser = chromium.launch(args=FLAGS)
        change_scale(open_page(browser, url, problems, viewport=SIZE))
        browser.close()
        print("changing the scale: sharp")
    assert not problems, problems


if __name__ == "__main__":
    main()
