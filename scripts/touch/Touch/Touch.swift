// A finger on Onyx in a simulator, through UIKit as a real one goes:
// the steps in the file TOUCH_STEPS names, one a line, in points from the
// screen's top left. Driven by scripts/touch.R (docs/ios.md, A finger through UIKit).
import XCTest

final class Touch: XCTestCase {
    func testSteps() throws {
        let env = ProcessInfo.processInfo.environment
        let path = env["TOUCH_STEPS"] ?? "/tmp/touch-steps.txt"
        let steps = try String(contentsOfFile: path, encoding: .utf8).split(separator: "\n").map(String.init)
        let app = XCUIApplication(bundleIdentifier: env["TOUCH_APP"] ?? "com.alkalinesoftware.onyx.dev")
        var launch: [String: String] = [:]
        for (k, v) in env where k.hasPrefix("TOUCH_ONYX_") { launch[String(k.dropFirst(6))] = v }
        app.launchEnvironment = launch
        app.launch()
        let screen = app.windows.firstMatch.frame.size
        func at(_ x: Double, _ y: Double) -> XCUICoordinate {
            app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x, dy: y))
        }
        _ = screen
        for line in steps {
            let parts = line.split(separator: " ", maxSplits: 1).map(String.init)
            guard let verb = parts.first else { continue }
            let rest = parts.count > 1 ? parts[1] : ""
            let n = rest.split(separator: ",").compactMap { Double($0.trimmingCharacters(in: .whitespaces)) }
            print("touch step \(line)")
            switch verb {
            case "wait": Thread.sleep(forTimeInterval: (n.first ?? 500) / 1000)
            case "tap": at(n[0], n[1]).tap()
            case "double": at(n[0], n[1]).doubleTap()
            case "hold": at(n[0], n[1]).press(forDuration: n.count > 2 ? n[2] / 1000 : 0.8)
            case "drag":
                // down at the first place, held so long, moved to the second, and lifted
                at(n[0], n[1]).press(forDuration: n.count > 4 ? n[4] / 1000 : 0.05, thenDragTo: at(n[2], n[3]))
            case "holddrag":
                at(n[0], n[1]).press(forDuration: n.count > 4 ? n[4] / 1000 : 0.8, thenDragTo: at(n[2], n[3]), withVelocity: .slow, thenHoldForDuration: 0.3)
            case "path":
                // fingers along their own ways: places "x,y@ms" from the step's start,
                // the last one where it lifts, and another finger's after "|"
                try Self.follow(rest.split(separator: "|").map { finger in
                    finger.split(separator: " ").compactMap { stop in
                        let v = stop.split(whereSeparator: { $0 == "," || $0 == "@" }).compactMap { Double($0) }
                        return v.count == 3 ? (CGPoint(x: v[0], y: v[1]), v[2] / 1000) : nil
                    }
                })
            case "type": app.typeText(rest)
            case "keys":
                // each letter pressed on the system keyboard, as a finger types: \n is Return
                for c in rest.replacingOccurrences(of: "\\n", with: "\n") {
                    let k = app.keyboards.firstMatch
                    let name = c == "\n" ? "Return" : c == " " ? "space" : String(c)
                    let tries = name == "Return" ? ["Return", "return", "Done", "done", "Go", "go", "Search", "search"] : [name, name.lowercased(), name.uppercased()]
                    if let hit = tries.map({ k.keys[$0] }).first(where: { $0.exists }) ?? tries.map({ k.buttons[$0] }).first(where: { $0.exists }) { hit.tap() } else { print("touch nokey \(name)") }
                }
            case "key":
                // a key of a joined keyboard, with what is held: cmd-shift-v
                let held = rest.split(separator: "-").map(String.init)
                var flags: XCUIElement.KeyModifierFlags = []
                for h in held.dropLast() { flags.insert(h == "cmd" ? .command : h == "shift" ? .shift : h == "alt" ? .option : .control) }
                app.typeKey(held.last ?? "", modifierFlags: flags)
            case "shot":
                let png = XCUIScreen.main.screenshot().pngRepresentation
                try png.write(to: URL(fileURLWithPath: rest))
            case "menu":
                // the system's edit menu's items, as accessibility reads them
                let items = app.menuItems.allElementsBoundByIndex.map { $0.label }
                print("touch menu \(items)")
            case "pick":
                app.menuItems[rest].firstMatch.tap()
            case "turn":
                // the device turned: left, right or upright; it stays so after
                XCUIDevice.shared.orientation = rest == "left" ? .landscapeLeft : rest == "right" ? .landscapeRight : .portrait
            default: print("touch unknown \(verb)")
            }
        }
    }

    /// Touches played as they are written, which XCTest's own drag has no words
    /// for (a finger that comes back, one that lands while a page still moves): its
    /// private event record, read by name as WebDriverAgent does.
    static func follow(_ fingers: [[(CGPoint, Double)]]) throws {
        typealias Make = @convention(c) (AnyObject, Selector, CGPoint, Double) -> Unmanaged<AnyObject>
        typealias Move = @convention(c) (AnyObject, Selector, CGPoint, Double) -> Void
        typealias Lift = @convention(c) (AnyObject, Selector, Double) -> Void
        typealias Named = @convention(c) (AnyObject, Selector, NSString) -> Unmanaged<AnyObject>
        typealias Send = @convention(c) (AnyObject, Selector, AutoreleasingUnsafeMutablePointer<NSError?>) -> Bool
        func does<T>(_ of: AnyObject, _ name: String, _: T.Type) -> (Selector, T) {
            let sel = NSSelectorFromString(name)
            return (sel, unsafeBitCast(of.method(for: sel), to: T.self))
        }
        func bare(_ name: String) -> AnyObject {
            (NSClassFromString(name) as AnyObject).perform(NSSelectorFromString("alloc")).takeUnretainedValue()
        }
        let empty = bare("XCSynthesizedEventRecord")
        let (named, name) = does(empty, "initWithName:", Named.self)
        let record = name(empty, named, "finger").takeUnretainedValue()
        for stops in fingers where !stops.isEmpty {
            let new = bare("XCPointerEventPath")
            let (begin, make) = does(new, "initForTouchAtPoint:offset:", Make.self)
            let path = make(new, begin, stops[0].0, stops[0].1).takeUnretainedValue()
            let (to, move) = does(path, "moveToPoint:atOffset:", Move.self)
            for stop in stops.dropFirst() { move(path, to, stop.0, stop.1) }
            let (up, lift) = does(path, "liftUpAtOffset:", Lift.self)
            lift(path, up, stops.last!.1)
            _ = record.perform(NSSelectorFromString("addPointerEventPath:"), with: path)
        }
        let (go, send) = does(record, "synthesizeWithError:", Send.self)
        var error: NSError?
        if !send(record, go, &error) { print("touch path error \(String(describing: error))") }
    }
}
