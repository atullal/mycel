#if os(macOS)
import AppKit
import SwiftUI

/// Only the bubble reveals actions. A visible strip also keeps the six-point
/// bridge to the buttons active, even for a tall message.
struct MessageActionArea {
    static let button: CGFloat = 28
    static let spacing: CGFloat = 1
    static let inset: CGFloat = 2
    static let bridge: CGFloat = 6
    static let height = button + 2 * inset

    let mine: Bool
    let count: Int

    var reservedWidth: CGFloat {
        guard count > 0 else { return 0 }
        return CGFloat(count) * Self.button + CGFloat(count - 1) * Self.spacing + 2 * Self.inset + Self.bridge
    }

    func contains(_ point: CGPoint, in bounds: CGRect, direction: LayoutDirection, revealed: Bool) -> Bool {
        guard count > 0, bounds.contains(point) else { return false }
        let left = mine == (direction == .leftToRight)
        let (_, bubble) = bounds.divided(atDistance: reservedWidth, from: left ? .minXEdge : .maxXEdge)
        return bubble.contains(point) || (revealed && abs(point.y - bounds.midY) <= Self.height / 2)
    }
}

/// A local AppKit tracking area follows the visible row through inspector
/// transitions. Pointer events use the current bounds, never a cached frame.
struct MessageActionTracker: NSViewRepresentable {
    let area: MessageActionArea
    @Binding var hovering: Bool

    final class TrackingView: NSView {
        var tracker: MessageActionTracker?
        var direction = LayoutDirection.leftToRight

        // Leave buttons, links, selection and context menus to SwiftUI.
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func mouseEntered(with event: NSEvent) { track(event) }
        override func mouseMoved(with event: NSEvent) { track(event) }
        override func mouseExited(with event: NSEvent) { tracker?.hovering = false }

        private func track(_ event: NSEvent) {
            guard let tracker else { return }
            let point = convert(event.locationInWindow, from: nil)
            let inside = tracker.area.contains(point, in: bounds, direction: direction, revealed: tracker.hovering)
            if inside != tracker.hovering { tracker.hovering = inside }
        }
    }

    func makeNSView(context: Context) -> TrackingView {
        let view = TrackingView()
        view.addTrackingArea(NSTrackingArea(rect: .zero, options: [
            .inVisibleRect, .activeInActiveApp, .mouseEnteredAndExited, .mouseMoved
        ], owner: view, userInfo: nil))
        return view
    }

    func updateNSView(_ view: TrackingView, context: Context) {
        view.tracker = self
        view.direction = context.environment.layoutDirection
    }
}
#endif
