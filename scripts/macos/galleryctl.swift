// galleryctl: reads and drives the zonus-ui gallery the way VoiceOver and a hand would, through the
// macOS Accessibility API and synthetic input. Used by scripts/macos-checks.sh.
//
//   galleryctl trusted                      whether this process may use the AX API
//   galleryctl tree PID                     the app's AX tree: role, subrole, title/description,
//                                           value, frame (screen points, top-left origin)
//   galleryctl find PID ROLE NAME           the frame of the first element of ROLE named NAME
//   galleryctl press PID ROLE NAME          AXPress on it
//   galleryctl setvalue PID ROLE NAME VALUE sets its AXValue (a slider's number)
//   galleryctl windows PID                  the app's windows and their frames
//   galleryctl screens                      each screen's frame | work area, top-left origin
//   galleryctl levels PID                   the app's windows and their window-server layers
//                                           (0 ordinary, 3 floating: always on top)
//   galleryctl move PID TITLE X Y           moves the window titled TITLE to X Y
//   galleryctl size PID TITLE W H           resizes it to W x H
//   galleryctl click X Y | drag X1 Y1 X2 Y2 [STEPS] | scroll X Y LINES_Y [PIXELS]
//   galleryctl keys CODE[:cmd|:shift|:alt]...   key presses by virtual key code
//   galleryctl type TEXT                    types TEXT as Unicode key events
import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

let args = Array(CommandLine.arguments.dropFirst())
func die(_ s: String) -> Never { FileHandle.standardError.write((s + "\n").data(using: .utf8)!); exit(1) }

func attr(_ e: AXUIElement, _ a: String) -> AnyObject? {
    var v: AnyObject?
    return AXUIElementCopyAttributeValue(e, a as CFString, &v) == .success ? v : nil
}
func str(_ e: AXUIElement, _ a: String) -> String? {
    guard let v = attr(e, a) else { return nil }
    if let s = v as? String { return s.isEmpty ? nil : s }
    if let n = v as? NSNumber { return n.stringValue }
    return nil
}
func frame(_ e: AXUIElement) -> CGRect? {
    guard let p = attr(e, kAXPositionAttribute), let s = attr(e, kAXSizeAttribute) else { return nil }
    var pt = CGPoint.zero, sz = CGSize.zero
    AXValueGetValue(p as! AXValue, .cgPoint, &pt)
    AXValueGetValue(s as! AXValue, .cgSize, &sz)
    return CGRect(origin: pt, size: sz)
}
func children(_ e: AXUIElement) -> [AXUIElement] { (attr(e, kAXChildrenAttribute) as? [AXUIElement]) ?? [] }
func name(_ e: AXUIElement) -> String { str(e, kAXTitleAttribute) ?? str(e, kAXDescriptionAttribute) ?? "" }
func app(_ pid: String) -> AXUIElement {
    guard let p = Int32(pid) else { die("not a pid: \(pid)") }
    return AXUIElementCreateApplication(p)
}
/// What the tree and find read of an element, in one request: each AX request waits for the
/// app's run loop, which while the app animates turns once a frame (16 ms a request).
struct Info {
    var role, sub, title, desc, value: String?
    var frame: CGRect?
    var kids: [AXUIElement]
    var name: String { title ?? desc ?? "" }
}
let infoKeys = [kAXRoleAttribute, kAXSubroleAttribute, kAXTitleAttribute, kAXDescriptionAttribute,
                kAXValueAttribute, kAXPositionAttribute, kAXSizeAttribute, kAXChildrenAttribute] as CFArray
func info(_ e: AXUIElement) -> Info {
    var out: CFArray?
    let r = AXUIElementCopyMultipleAttributeValues(e, infoKeys, AXCopyMultipleAttributeOptions(rawValue: 0), &out)
    let v = r == .success ? (out as? [AnyObject]) ?? [] : []
    guard v.count == 8 else {
        return Info(role: str(e, kAXRoleAttribute), sub: str(e, kAXSubroleAttribute), title: str(e, kAXTitleAttribute),
                    desc: str(e, kAXDescriptionAttribute), value: str(e, kAXValueAttribute), frame: frame(e), kids: children(e))
    }
    // A missing attribute comes back as an AXValue holding the error.
    func s(_ o: AnyObject) -> String? {
        if let t = o as? String { return t.isEmpty ? nil : t }
        if let n = o as? NSNumber { return n.stringValue }
        return nil
    }
    func ax(_ o: AnyObject, _ t: AXValueType) -> AXValue? {
        CFGetTypeID(o) == AXValueGetTypeID() && AXValueGetType(o as! AXValue) == t ? (o as! AXValue) : nil
    }
    var f: CGRect?
    if let p = ax(v[5], .cgPoint), let z = ax(v[6], .cgSize) {
        var pt = CGPoint.zero, sz = CGSize.zero
        AXValueGetValue(p, .cgPoint, &pt)
        AXValueGetValue(z, .cgSize, &sz)
        f = CGRect(origin: pt, size: sz)
    }
    return Info(role: s(v[0]), sub: s(v[1]), title: s(v[2]), desc: s(v[3]), value: s(v[4]), frame: f,
                kids: (v[7] as? [AXUIElement]) ?? [])
}
func walk(_ e: AXUIElement, _ depth: Int, _ f: (AXUIElement, Info, Int) -> Bool) {
    let i = info(e)
    if !f(e, i, depth) { return }
    for c in i.kids { walk(c, depth + 1, f) }
}
func find(_ pid: String, _ role: String, _ n: String) -> AXUIElement {
    var found: AXUIElement?
    walk(app(pid), 0) { e, i, _ in
        if found != nil { return false }
        if i.role == role && i.name == n { found = e; return false }
        return true
    }
    guard let f = found else { die("no \(role) named \(n)") }
    return f
}
func fmt(_ r: CGRect?) -> String {
    guard let r = r else { return "-" }
    return String(format: "%.0f,%.0f %.0fx%.0f", r.origin.x, r.origin.y, r.width, r.height)
}
let src = CGEventSource(stateID: .hidSystemState)
// Between the events of a click or a key (PAUSE) and between key events (STEP). A drag keeps
// slower steps (DRAG_*): measured on macOS 26, a drag between two windows paced 30/10 ms missed
// its target once in six runs, paced 10/3 ms every time. The checks then wait for what the
// gesture should do, not for a fixed time.
let PAUSE: useconds_t = 30_000, STEP: useconds_t = 10_000
let DRAG_PAUSE: useconds_t = 100_000, DRAG_STEP: useconds_t = 25_000, DRAG_LAND: useconds_t = 150_000
func mouse(_ t: CGEventType, _ p: CGPoint) {
    CGEvent(mouseEventSource: src, mouseType: t, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
}

switch args.first {
case "trusted":
    print(AXIsProcessTrusted() ? "trusted" : "not trusted")
case "tree":
    walk(app(args[1]), 0) { _, i, d in
        let sub = i.sub.map { "/" + $0 } ?? ""
        let v = i.value.map { " value=\($0)" } ?? ""
        print(String(repeating: "  ", count: d) + "\(i.role ?? "?")\(sub) \"\(i.name)\"\(v) [\(fmt(i.frame))]")
        return true
    }
case "find":
    print(fmt(frame(find(args[1], args[2], args[3]))))
case "press":
    let r = AXUIElementPerformAction(find(args[1], args[2], args[3]), kAXPressAction as CFString)
    if r != .success { die("AXPress: \(r.rawValue)") }
case "setvalue":
    let r = AXUIElementSetAttributeValue(find(args[1], args[2], args[3]), kAXValueAttribute as CFString, NSNumber(value: Double(args[4])!))
    if r != .success { die("set AXValue: \(r.rawValue)") }
case "windows":
    for w in (attr(app(args[1]), kAXWindowsAttribute) as? [AXUIElement]) ?? [] {
        print("\"\(name(w))\" [\(fmt(frame(w)))]")
    }
case "screens":
    let all = NSScreen.screens
    let top = all.first?.frame.height ?? 0
    let flip = { (r: CGRect) in CGRect(x: r.origin.x, y: top - r.origin.y - r.height, width: r.width, height: r.height) }
    for s in all { print("\(fmt(flip(s.frame))) | \(fmt(flip(s.visibleFrame)))") }
case "levels":
    let pid = Int32(args[1])!
    let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]]) ?? []
    for w in list where (w[kCGWindowOwnerPID as String] as? Int32) == pid {
        print("\"\(w[kCGWindowName as String] as? String ?? "")\" \(w[kCGWindowLayer as String] as? Int ?? -1)")
    }
case "move":
    let wins = (attr(app(args[1]), kAXWindowsAttribute) as? [AXUIElement]) ?? []
    guard let w = wins.first(where: { name($0) == args[2] }) else { die("no window \(args[2])") }
    var p = CGPoint(x: Double(args[3])!, y: Double(args[4])!)
    let v = AXValueCreate(.cgPoint, &p)!
    let r = AXUIElementSetAttributeValue(w, kAXPositionAttribute as CFString, v)
    if r != .success { die("move: \(r.rawValue)") }
case "size":
    let wins = (attr(app(args[1]), kAXWindowsAttribute) as? [AXUIElement]) ?? []
    guard let w = wins.first(where: { name($0) == args[2] }) else { die("no window \(args[2])") }
    var z = CGSize(width: Double(args[3])!, height: Double(args[4])!)
    let v = AXValueCreate(.cgSize, &z)!
    let r = AXUIElementSetAttributeValue(w, kAXSizeAttribute as CFString, v)
    if r != .success { die("size: \(r.rawValue)") }
case "click":
    let p = CGPoint(x: Double(args[1])!, y: Double(args[2])!)
    mouse(.mouseMoved, p); usleep(PAUSE)
    mouse(.leftMouseDown, p); usleep(PAUSE); mouse(.leftMouseUp, p)
case "drag":
    let a = CGPoint(x: Double(args[1])!, y: Double(args[2])!), b = CGPoint(x: Double(args[3])!, y: Double(args[4])!)
    let steps = args.count > 5 ? Int(args[5])! : 20
    mouse(.mouseMoved, a); usleep(DRAG_PAUSE); mouse(.leftMouseDown, a); usleep(DRAG_PAUSE)
    for i in 1...steps {
        let t = Double(i) / Double(steps)
        mouse(.leftMouseDragged, CGPoint(x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t)); usleep(DRAG_STEP)
    }
    usleep(DRAG_LAND); mouse(.leftMouseUp, b)
case "hold":
    // A drag that stays held: the pointer down at a and moved to b, not released (`release`).
    let a = CGPoint(x: Double(args[1])!, y: Double(args[2])!), b = CGPoint(x: Double(args[3])!, y: Double(args[4])!)
    let steps = args.count > 5 ? Int(args[5])! : 20
    mouse(.mouseMoved, a); usleep(DRAG_PAUSE); mouse(.leftMouseDown, a); usleep(DRAG_PAUSE)
    for i in 1...steps {
        let t = Double(i) / Double(steps)
        mouse(.leftMouseDragged, CGPoint(x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t)); usleep(DRAG_STEP)
    }
case "release":
    mouse(.leftMouseUp, CGPoint(x: Double(args[1])!, y: Double(args[2])!))
case "scroll":
    let p = CGPoint(x: Double(args[1])!, y: Double(args[2])!)
    mouse(.mouseMoved, p); usleep(PAUSE)
    let pixels = args.count > 4
    let n = Int32(args[3])!
    let e = CGEvent(scrollWheelEvent2Source: src, units: pixels ? .pixel : .line, wheelCount: 1, wheel1: n, wheel2: 0, wheel3: 0)!
    e.post(tap: .cghidEventTap)
case "keys":
    // Each modifier as a key of its own, pressed before and released after, as a hand does: a
    // flag on the key alone leaves the app (winit) thinking the modifier is still held.
    let mods: [(String, CGKeyCode, CGEventFlags)] = [("cmd", 55, .maskCommand), ("shift", 56, .maskShift), ("alt", 58, .maskAlternate)]
    func post(_ code: CGKeyCode, _ down: Bool, _ flags: CGEventFlags) {
        let e = CGEvent(keyboardEventSource: src, virtualKey: code, keyDown: down)!
        e.flags = flags
        e.post(tap: .cghidEventTap); usleep(STEP)
    }
    for k in args.dropFirst() {
        let parts = k.split(separator: ":")
        let held = mods.filter { parts.count > 1 && parts[1].contains($0.0) }
        var flags: CGEventFlags = []
        for m in held { flags.insert(m.2); post(m.1, true, flags) }
        post(CGKeyCode(Int(parts[0])!), true, flags)
        post(CGKeyCode(Int(parts[0])!), false, flags)
        for m in held.reversed() { flags.remove(m.2); post(m.1, false, flags) }
        usleep(PAUSE)
    }
case "type":
    for ch in args[1] {
        let u = Array(String(ch).utf16)
        for down in [true, false] {
            let e = CGEvent(keyboardEventSource: src, virtualKey: 0, keyDown: down)!
            e.keyboardSetUnicodeString(stringLength: u.count, unicodeString: u)
            e.post(tap: .cghidEventTap); usleep(STEP)
        }
    }
default:
    die("usage: see the comment at the top of galleryctl.swift")
}
