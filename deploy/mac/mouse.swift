// The mouse and the keyboard for try-window.sh: click X Y, double X Y, drag X Y TO_X TO_Y, key CODE [cmd,alt,ctrl,shift], type TEXT.
import CoreGraphics
import Foundation

let words = CommandLine.arguments.dropFirst().map { $0 }
let source = CGEventSource(stateID: .hidSystemState)
func wait(_ milliseconds: UInt32) { usleep(milliseconds * 1000) }
func mouse(_ kind: CGEventType, _ at: CGPoint, _ count: Int64 = 1) {
    let event = CGEvent(mouseEventSource: source, mouseType: kind, mouseCursorPosition: at, mouseButton: .left)!
    event.setIntegerValueField(.mouseEventClickState, value: count)
    event.post(tap: .cghidEventTap)
    wait(40)
}
func point(_ at: Int) -> CGPoint { CGPoint(x: Double(words[at])!, y: Double(words[at + 1])!) }

switch words.first {
case "click", "double":
    let at = point(1)
    mouse(.mouseMoved, at)
    for count in 1...(words[0] == "double" ? 2 : 1) {
        mouse(.leftMouseDown, at, Int64(count))
        mouse(.leftMouseUp, at, Int64(count))
    }
case "drag":
    let (from, to) = (point(1), point(3))
    mouse(.mouseMoved, from)
    mouse(.leftMouseDown, from)
    for step in 1...40 {
        let part = Double(step) / 40
        mouse(.leftMouseDragged, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part))
    }
    wait(200)
    mouse(.leftMouseUp, to)
case "key":
    var flags: CGEventFlags = []
    for name in (words.count > 2 ? words[2] : "").split(separator: ",") {
        switch name {
        case "cmd": flags.insert(.maskCommand)
        case "alt": flags.insert(.maskAlternate)
        case "ctrl": flags.insert(.maskControl)
        default: flags.insert(.maskShift)
        }
    }
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(words[1])!, keyDown: down)!
        event.flags = flags
        event.post(tap: .cghidEventTap)
        wait(60)
    }
case "type":
    for unit in words[1].utf16 {
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: down)!
            event.keyboardSetUnicodeString(stringLength: 1, unicodeString: [unit])
            event.post(tap: .cghidEventTap)
            wait(40)
        }
    }
default:
    print("click, double, drag, key or type")
    exit(2)
}
