#!/usr/bin/env python3
"""Renders side.svg to side.bmp, the picture of the installer's windows. Needs rsvg-convert and Pillow.
Windows Installer stretches it to the window, so it has twice the size of a window at 100%."""
import io, pathlib, subprocess
from PIL import Image
here = pathlib.Path(__file__).parent
png = subprocess.run(["rsvg-convert", "-w", "986", "-h", "624", here / "side.svg"], check=True, stdout=subprocess.PIPE).stdout
Image.open(io.BytesIO(png)).convert("RGB").quantize(255).save(here / "side.bmp")
