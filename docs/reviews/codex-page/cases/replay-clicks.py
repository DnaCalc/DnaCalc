"""Run one timing case against the prebuilt page. Python 3 standard library only."""
import argparse
from contextlib import contextmanager
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import socket
import subprocess
from threading import Thread
from time import sleep
from urllib.request import Request, urlopen


class QuietFiles(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


@contextmanager
def browser(bundle):
    with ThreadingHTTPServer(('127.0.0.1', 0), partial(QuietFiles, directory=bundle)) as page:
        Thread(target=page.serve_forever, daemon=True).start()
        with socket.socket() as free:
            free.bind(('127.0.0.1', 0))
            port = free.getsockname()[1]
        with subprocess.Popen([os.environ['CHROMEDRIVER'], f'--port={port}'],
                              stdout=subprocess.DEVNULL) as driver:
            root = f'http://127.0.0.1:{port}/session'
            def request(path, data, method=None):
                payload = None if data is None else json.dumps(data).encode()
                req = Request(root + path, payload, {'Content-Type': 'application/json'}, method=method)
                with urlopen(req, timeout=40) as reply:
                    return json.load(reply)['value']
            try:
                sleep(0.8)
                args = ['--headless=new', '--disable-background-networking', '--disable-sync',
                        '--no-first-run', '--no-proxy-server', '--disable-dev-shm-usage',
                        '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1, EXCLUDE localhost',
                        '--window-size=1250,820', '--force-device-scale-factor=1']
                if os.environ.get('DNACALC_CHROME_NO_SANDBOX') == '1':
                    args.append('--no-sandbox')
                chrome = {'binary': os.environ['DNACALC_CHROME_BINARY'], 'args': args}
                session = request('', {'capabilities': {'alwaysMatch': {'goog:chromeOptions': chrome}}})
                root += '/' + session['sessionId']
                try:
                    request('/url', {'url': f'http://127.0.0.1:{page.server_port}/'})
                    yield request
                finally:
                    request('', None, 'DELETE')
            finally:
                if driver.poll() is None:
                    driver.terminate()
                page.shutdown()


def replay(call, case):
    def js(code, *args):
        return call('/execute/sync', {'script': 'return ' + code, 'args': list(args)})

    def dev(cmd, **params):
        call('/goog/cdp/execute', {'cmd': 'Input.' + cmd, 'params': params})

    def click(x, y, hold=0):
        dev('dispatchMouseEvent', type='mouseMoved', x=x, y=y)
        sleep(0.15)
        for kind in ['mousePressed', 'mouseReleased']:
            dev('dispatchMouseEvent', type=kind, x=x, y=y, button='left', clickCount=1)
            sleep(hold if kind == 'mousePressed' else 0.4)

    def point(expression):
        return js('''(()=>{const b=(''' + expression + ''').getBoundingClientRect();
            return [Math.round(b.x+b.width/2),Math.round(b.y+b.height/2)]})()''')

    def label(text, index=0):
        click(*point(f"""[...document.querySelectorAll('body *')].filter(e=>
            e.getClientRects().length && e.innerText?.trim()==={json.dumps(text)}).at({index})"""))

    def element(xpath):
        ref = call('/element', {'using': 'xpath', 'value': xpath})
        return '/element/' + next(iter(ref.values()))

    def key(name, number):
        for kind in ['keyDown', 'keyUp']:
            dev('dispatchKeyEvent', type=kind, key=name, code=name, windowsVirtualKeyCode=number)
        sleep(0.4)

    for _ in range(150):
        if js("!!document.querySelector('[data-cell=A1]')"):
            break
        sleep(0.2)
    sleep(0.6)
    if case == 'side':
        path = str(Path(__file__).resolve().with_name('orders.xlsx'))
        call(element("//input[@data-dnacalc='open-file']") + '/value', {'text': path})
        sleep(1.6)
        click(*point("document.querySelector('[data-cell=A1]')"))
    click(*point("document.querySelector('.dna-bar-label')"))
    if case == 'side':
        label('Side by side with')
        label('Board', -1)
        sleep(0.6)
        click(*point("document.querySelector('[data-cell=C12]')"), hold=0.130)
        print(js("document.body.innerText.split('Ready').at(-1)"))
        key('Delete', 46)
        sleep(0.6)
        print('E3 after Delete, expected 360, observed', js("document.querySelector('[data-cell=E3]').innerText"))
    else:
        label('Board')
        label('Sales')
        sleep(0.6)
        for deal in ('Shop', 'Market'):
            dev('insertText', text=deal)
            key('Enter', 13)
        key('Escape', 27)
        label('Shop')
        key('Enter', 13)
        click(*point("document.querySelector('input[aria-label=Value]')"))
        for digit in '450':
            for kind in ['keyDown', 'keyUp']:
                dev('dispatchKeyEvent', type=kind, key=digit, code='Digit'+digit,
                    windowsVirtualKeyCode=ord(digit), text=digit)
            sleep(0.05)
        sleep(0.65)
        call(element("//button[normalize-space(.)='Next']") + '/click', {})
        sleep(0.6)
        print(js("document.body.innerText.split('Ready').at(-1)"))
        label('Previous')
        print('Shop Value, expected 450, observed', repr(js("document.querySelector('input[aria-label=Value]').value")))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', choices=['side', 'next'])
    parser.add_argument('bundle', type=Path)
    options = parser.parse_args()
    if not (options.bundle / 'boot.js').is_file():
        parser.error('Pass the calc-page bundle directory')
    with browser(options.bundle.resolve()) as request:
        replay(request, options.case)
