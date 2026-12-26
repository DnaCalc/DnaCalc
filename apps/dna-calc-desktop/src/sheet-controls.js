// Says where the controls of add-ins stand that have windows of their own over the page (app/sheet_controls.rs), each time
// that changes, in device pixels: left, top, width and height, and then the left, top, right and bottom of what shows of it.
(() => {
    const host = window.chrome?.webview;
    if (!host || window !== window.top) return;
    const mark = "desktop:sheet-controls:";
    const steps = [0, 0.25, 0.5, 0.75, 1];
    let controls = [];
    let told = "{}";
    let timer;

    function place(name) {
        let best = null;
        for (const element of document.querySelectorAll("[data-worksheet-picture]")) {
            if (element.dataset.worksheetPicture !== name) continue;
            const at = element.getBoundingClientRect();
            let { left, top, right, bottom } = at;
            for (let around = element.parentElement; around; around = around.parentElement) {
                const style = getComputedStyle(around);
                if (style.overflowX === "visible" && style.overflowY === "visible") continue;
                const room = around.getBoundingClientRect();
                left = Math.max(left, room.left);
                top = Math.max(top, room.top);
                right = Math.min(right, room.left + around.clientLeft + around.clientWidth);
                bottom = Math.min(bottom, room.top + around.clientTop + around.clientHeight);
            }
            const [width, height] = [right - left, bottom - top];
            // Over a frozen pane's edge there are several pieces, and a window has one place.
            if (width < 3 || height < 3 || best && best.area >= width * height) continue;
            // A window stands over the page: it goes while a menu or a dialog covers a part of its place.
            const free = (x, y) => {
                const there = document.elementFromPoint(left + 1 + x * (width - 2), top + 1 + y * (height - 2));
                return there && element.contains(there);
            };
            const seen = steps.every(x => steps.every(y => free(x, y)));
            const sides = [at.left, at.top, at.width, at.height, left - at.left, top - at.top, right - at.left, bottom - at.top];
            best = { area: width * height, sides: seen ? sides.map(side => Math.round(side * devicePixelRatio)) : null };
        }
        return best?.sides ?? null;
    }

    function look() {
        const now = JSON.stringify(Object.fromEntries(controls.map(one => [one.control, place(one.name)])));
        if (now === told) return;
        told = now;
        host.postMessage(mark + now);
    }

    host.addEventListener("message", ({ data }) => {
        if (typeof data !== "string" || !data.startsWith(mark)) return;
        controls = JSON.parse(data.slice(mark.length));
        told = "";
        clearInterval(timer);
        if (controls.length) timer = setInterval(look, 50);
        look();
    });
})();
