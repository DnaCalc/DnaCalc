// The page's title bar as the window's own on Windows (dc-c6lku). The bar is the page's (`.dna-book-mast` of dna-shell); the
// window keeps minimize, maximize and close, and the top edge (calc-platform-desktop, title_bar.rs). This script tells it
// the bar's colors, and what the mouse does in the bar where no button is.
(() => {
    const host = window.chrome?.webview;
    if (!host || window !== window.top) return;
    const mark = "desktop:title-bar:";
    const say = text => host.postMessage(mark + text);
    const HEIGHT = 40;

    // The style's side of it. The root may not be there yet.
    const wear = () => document.documentElement?.setAttribute("data-dna-own-bar", "");
    if (document.documentElement) wear();
    else new MutationObserver((_, all) => { if (document.documentElement) { all.disconnect(); wear(); } }).observe(document, { childList: true });

    const isBar = element => element instanceof Element && element.matches(".dna-book-mast");
    const ink = document.createElement("canvas").getContext("2d");
    const hex = color => {
        ink.fillStyle = "#000000";
        ink.fillStyle = color;
        return /^#[0-9a-f]{6}$/.test(ink.fillStyle) ? ink.fillStyle : null;
    };
    let told = "";
    const tell = event => {
        if (!isBar(event.target)) return;
        const style = getComputedStyle(event.target);
        const colors = [hex(style.backgroundColor), hex(style.color)];
        const now = `here ${colors.join(" ")}`;
        if (colors.every(Boolean) && now !== told) say(told = now);
    };
    document.addEventListener("animationstart", tell, true);
    document.addEventListener("transitionend", tell, true);

    // Where the window moves: the bar without its buttons, and what stands at its place before there is a bar or while a
    // dialog holds the page.
    const USED = "button, input, select, textarea, a, form, .dna-quick-access, .dna-view-menu";
    const moves = event => {
        const at = event.target;
        if (event.clientY >= HEIGHT || !(at instanceof Element)) return false;
        const bar = at.closest(".dna-book-mast");
        return bar ? !at.closest(USED) : at.matches("html, body, dialog, .dna-workbook, .dna-loading");
    };
    // The window moves when the mouse does, and not at the press: Windows holds the mouse for as long as it moves a window,
    // and the second press of a double click would be lost in that.
    let held = null;
    // The press before this one. Counted here, because the double click was not heard by `detail` in WebView2.
    let before = null;
    const near = (event, at, far) => Math.hypot(event.screenX - at.x, event.screenY - at.y) < far;
    window.addEventListener("mousedown", event => {
        const last = before;
        held = before = null;
        if (event.button !== 0 || !moves(event)) return;
        // The keys stay where they are.
        event.preventDefault();
        if (last && event.timeStamp - last.when <= 500 && near(event, last, 5)) return say("size");
        held = before = { x: event.screenX, y: event.screenY, when: event.timeStamp };
    }, true);
    window.addEventListener("mousemove", event => {
        if (!held) return;
        if (!(event.buttons & 1)) held = null;
        else if (!near(event, held, 3)) {
            held = before = null;
            say("drag");
        }
    }, true);
    window.addEventListener("mouseup", () => { held = null; }, true);
    const menu = event => {
        event.preventDefault();
        event.stopPropagation();
        say(`menu ${Math.round(event.clientX * devicePixelRatio)} ${Math.round(event.clientY * devicePixelRatio)}`);
    };
    window.addEventListener("contextmenu", event => { if (moves(event)) menu(event); }, true);
    // A button of the bar without a menu of its own has the window's, and never the browser's.
    window.addEventListener("contextmenu", event => {
        if (!event.defaultPrevented && event.target instanceof Element && event.target.closest(".dna-book-mast") && !event.target.closest("input, textarea")) menu(event);
    });
    // Letting Alt go after that is not a call for the ribbon's letters.
    let opened = false;
    window.addEventListener("keyup", event => {
        if (opened && event.key === "Alt") event.stopImmediatePropagation();
        opened = opened && event.key !== "Alt";
    }, true);
    window.addEventListener("keydown", event => {
        opened = false;
        if (event.code === "Space" && event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey) {
            event.preventDefault();
            opened = true;
            say("menu");
        }
    }, true);
    host.addEventListener("message", event => {
        if (typeof event.data !== "string" || !event.data.startsWith(mark)) return;
        document.documentElement.toggleAttribute("data-dna-inactive", event.data === `${mark}inactive`);
    });
})();
