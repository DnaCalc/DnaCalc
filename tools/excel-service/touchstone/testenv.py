"""Gives the touchstone unit tests their own state root, endpoint, socket and desktop name.

Imported first by every test module.  It must never let a test reach a running broker: the broker's
default state folder, endpoint file, relay socket and desktop name are all replaced by names under a
temporary root, and TOUCHSTONE_TEST_STATE_ROOT makes the broker's own guard refuse any other state
folder (dc-wd7co: running these tests stopped the production broker twice on Windows)."""
import atexit
import os
import shutil
import tempfile
from pathlib import Path

ROOT_ENV = "TOUCHSTONE_TEST_STATE_ROOT"

if ROOT_ENV not in os.environ:
    _root = Path(tempfile.mkdtemp(prefix="touchstone-test-")).resolve()
    atexit.register(shutil.rmtree, _root, True)
    os.environ[ROOT_ENV] = str(_root)
    os.environ["TOUCHSTONE_ENDPOINT"] = str(_root / "no-broker" / "endpoint.json")
    os.environ["TOUCHSTONE_SOCKET"] = str(_root / "no-broker" / "excel.sock")
    os.environ["TOUCHSTONE_DESKTOP"] = "DnaCalcTest%d" % os.getpid()
    os.environ["TOUCHSTONE_DEFAULT_STATE"] = str(_root / "default-state")
# every TemporaryDirectory of a test lands under the root
tempfile.tempdir = os.environ[ROOT_ENV]
