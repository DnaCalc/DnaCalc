// The page's title bar as the window's own on Windows (dc-c6lku), on a Mac, and on Omarchy where the window floats (below).
// The bar is the page's (`.dna-book-mast` of dna-shell); the window keeps its three buttons, and on Windows the top edge
// (calc-platform-desktop, title_bar.rs). This script tells it the bar's colors, and what the mouse does in the bar where no
// button is.
(() => {
    const host = window.chrome?.webview;
    if (!host || window !== window.top) return;
    const mark = "desktop:title-bar:";
    const say = text => host.postMessage(mark + text);
    const HEIGHT = 40;
    const MAC = navigator.platform.startsWith("Mac");

    // The style's side of it. The root may not be there yet.
    const wear = () => document.documentElement?.setAttribute("data-dna-own-bar", MAC ? "mac" : "");
    // On Omarchy the program says when this is the window's only bar, and the page draws the buttons too, as the desktop's
    // theme has them (desktop_bar.rs). In a row of tiles a window has no buttons.
    const omarchy = window.__dnacalcHostDesktop;
    const bare = () => omarchy && !document.documentElement?.hasAttribute("data-dna-own-bar");
    const NAMES = { close: "Close", tile: "Put among the tiles", maximize: "Maximize", minimize: "Minimize", front: "Bring to the front", back: "Send to the back" };
    // For a theme without pictures of its own. The lines are those of Omarchy's buttons.
    const LINES = { close: "M5 5l10 10M15 5L5 15", maximize: "M5 5h10v10H5z", minimize: "M5 10h10", tile: "M5 5h10v10H5zM11 5v10M11 10h4", front: "M5 13l5-6 5 6z", back: "M5 7l5 6 5-6z" };
    // While the person works in another window. In a row of tiles only a theme's own title bar shows that.
    let away = false;
    const fade = () => {
        const root = document.documentElement;
        root.toggleAttribute("data-dna-inactive", away && (!bare() || root.hasAttribute("data-dna-theme-bar")));
    };
    const drawButtons = () => {
        document.querySelectorAll(".dna-window-buttons").forEach(old => old.remove());
        const root = document.documentElement;
        root.style.setProperty("--dna-window-buttons", "0px");
        root.style.removeProperty("--dna-window-buttons-left");
        fade();
        if (bare() || !document.body) return;
        const look = omarchy.look;
        const wanted = look && omarchy.follows() ? look.buttons : ["close", "tile", "maximize", "minimize"].map(action => ({ action, side: "right", size: 20 }));
        for (const side of ["left", "right"]) {
            const group = document.createElement("div");
            group.className = "dna-window-buttons";
            group.dataset.side = side;
            for (const wish of wanted.filter(one => one.side === side)) {
                const button = document.createElement("button");
                button.type = "button";
                button.tabIndex = -1;
                button.title = button.ariaLabel = NAMES[wish.action];
                button.dataset.action = wish.action;
                button.style.setProperty("--size", `${wish.size}px`);
                if (wish.image) {
                    for (const [name, image] of [["", wish.image], ["-away", wish.away], ["-under", wish.under]])
                        if (image) button.style.setProperty(`--image${name}`, `url("${image}")`);
                } else {
                    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
                    svg.setAttribute("viewBox", "0 0 20 20");
                    svg.appendChild(document.createElementNS(svg.namespaceURI, "path")).setAttribute("d", LINES[wish.action]);
                    button.append(svg);
                }
                // The keys stay where they are.
                button.addEventListener("mousedown", event => event.preventDefault());
                button.addEventListener("click", () => say(`button ${wish.action}`));
                group.append(button);
            }
            if (!group.childElementCount) continue;
            document.body.append(group);
            root.style.setProperty(side === "left" ? "--dna-window-buttons-left" : "--dna-window-buttons", `${Math.ceil(group.getBoundingClientRect().width)}px`);
        }
    };
    if (omarchy) {
        window.addEventListener("dnacalc-look", drawButtons);
        document.addEventListener("DOMContentLoaded", drawButtons);
        say("here");
    } else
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
    if (!omarchy) {
        document.addEventListener("animationstart", tell, true);
        document.addEventListener("transitionend", tell, true);
    }

    // Where the window moves: the bar without its buttons, and what stands at its place before there is a bar or while a
    // dialog holds the page.
    const USED = "button, input, select, textarea, a, form, .dna-quick-access, .dna-view-menu";
    const moves = event => {
        const at = event.target;
        if (bare() || event.clientY >= HEIGHT || !(at instanceof Element)) return false;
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
        // A Mac's windows have no menu of their own.
        if (MAC) return;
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
        if (!MAC && event.code === "Space" && event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey) {
            event.preventDefault();
            opened = true;
            say("menu");
        }
    }, true);
    host.addEventListener("message", event => {
        if (typeof event.data !== "string" || !event.data.startsWith(mark)) return;
        const said = event.data.slice(mark.length);
        // A Mac's buttons stand at the start of the bar, and take other room in each of its versions and none in full screen.
        const room = /^room (\d+)$/.exec(said);
        if (room) {
            document.documentElement.style.setProperty("--dna-window-start", `${room[1]}px`);
        } else if (said === "own" || said === "desktop") {
            document.documentElement.toggleAttribute("data-dna-own-bar", said === "own");
            drawButtons();
        } else {
            away = said === "inactive";
            fade();
        }
    });
})();
