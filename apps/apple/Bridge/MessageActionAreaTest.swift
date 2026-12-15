import SwiftUI

/// Exercise the same bubble in both directions and across layout transitions.
@main
struct MessageActionAreaTest {
    @MainActor static func main() {
        for direction: LayoutDirection in [.leftToRight, .rightToLeft] {
            for mine in [false, true] {
                let left = direction == .leftToRight ? mine : !mine
                for (count, width) in [(4, 125), (1, 38), (3, 96), (1, 38), (0, 0)] {
                    let area = MessageActionArea(mine: mine, count: count)
                    precondition(area.reservedWidth == CGFloat(width))
                    for height in [33, 94, 257] {
                        let text = CGRect(x: 180, y: 12, width: 93, height: height)
                        let slot = CGRect(x: left ? 180 - width : 273, y: 12, width: width, height: height)
                        let bounds = text.union(slot)
                        func active(_ point: CGPoint, revealed: Bool) -> Bool {
                            area.contains(point, in: bounds, direction: direction, revealed: revealed)
                        }
                        for x in [text.minX + 1, text.midX, text.maxX - 1] {
                            for y in [text.minY + 1, text.midY, text.maxY - 1] {
                                let point = CGPoint(x: x, y: y)
                                precondition(active(point, revealed: false) == (count > 0))
                                precondition(active(point, revealed: true) == (count > 0))
                            }
                        }
                        for x in stride(from: slot.minX + 0.5, to: slot.maxX, by: 1) {
                            for dy: CGFloat in [-17, -15, 0, 15, 17] {
                                let point = CGPoint(x: x, y: slot.midY + dy)
                                precondition(!active(point, revealed: false))
                                precondition(active(point, revealed: true) == (abs(dy) < 16))
                            }
                        }
                        for x in [bounds.minX - 1, bounds.maxX + 1] {
                            precondition(!active(CGPoint(x: x, y: bounds.midY), revealed: true))
                        }
                    }
                }
            }
        }
        // Reproduce the inspector geometry with no window, app launch or
        // physical mouse. Delay binding readback for the whole sequence.
        let view = MessageActionTracker.TrackingView(frame: CGRect(x: 0, y: 0, width: 131, height: 33))
        var changes = [Bool]()
        view.tracker = MessageActionTracker(area: MessageActionArea(mine: true, count: 1),
                                           hovering: Binding(get: { false }, set: { changes.append($0) }))
        let button = CGPoint(x: 16, y: 16.5)
        precondition(view.hitTest(button) == nil)
        for _ in 0..<10 {
            changes.removeAll()
            view.move(to: button, visible: view.bounds)
            precondition(changes.isEmpty)
            view.move(to: CGPoint(x: 84.5, y: 16.5), visible: view.bounds)
            view.move(to: CGPoint(x: 34, y: 16.5), visible: view.bounds)
            view.move(to: button, visible: view.bounds)
            precondition(changes == [true])
            view.move(to: button, visible: .zero)
            precondition(changes == [true, false])
        }
        // Open a popover over the active strip, miss the exit event and
        // dismiss with the pointer over the controls. Re-entry is required.
        let bubble = CGPoint(x: 84.5, y: 16.5)
        changes.removeAll()
        view.move(to: bubble, visible: view.bounds)
        view.tracker?.suspended = true
        view.move(to: bubble, visible: view.bounds)
        view.tracker?.suspended = false
        view.move(to: button, visible: view.bounds)
        precondition(!view.revealed && changes == [true])
        view.move(to: bubble, visible: view.bounds)
        precondition(view.revealed && changes == [true, true])
        view.tracker = MessageActionTracker(area: MessageActionArea(mine: true, count: 4),
                                           hovering: .constant(false))
        view.move(to: button, visible: view.bounds)
        precondition(!view.revealed)
        print("Message action areas passed for both sides and directions, compact and expanded strips, and tall bubbles")
    }
}
