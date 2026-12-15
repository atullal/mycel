#if os(macOS)
import AppKit
import SwiftUI

/// Only the bubble reveals actions. A visible strip also keeps the six-point
/// bridge to the buttons active, even for a tall message.
struct MessageActionArea: Equatable {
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
    var suspended = false
    @Binding var hovering: Bool

    final class TrackingView: NSView {
        var tracker: MessageActionTracker? {
            didSet {
                // A popover can consume the exit event. Never carry the
                // old bridge into a new slot or a newly dismissed menu.
                if tracker?.suspended == true || oldValue?.area != tracker?.area {
                    revealed = false
                }
            }
        }
        var direction = LayoutDirection.leftToRight
        // AppKit may deliver several movements before SwiftUI updates the
        // binding. The very first move off the bubble needs the current state.
        var revealed = false

        // Leave buttons, links, selection and context menus to SwiftUI.
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func mouseEntered(with event: NSEvent) { track(event.locationInWindow) }
        override func mouseMoved(with event: NSEvent) { track(event.locationInWindow) }
        override func mouseExited(with event: NSEvent) {
            // The inspector can invalidate a tracking area under a stationary
            // pointer. An exit alone does not establish that it left the row.
            guard revealed, let window else { return }
            track(window.mouseLocationOutsideOfEventStream)
        }

        private func track(_ location: NSPoint) {
            let point = convert(location, from: nil)
            move(to: point, visible: visibleRect)
        }

        func move(to point: NSPoint, visible: CGRect) {
            guard let tracker, !tracker.suspended else { return }
            let inside = visible.contains(point) && tracker.area.contains(
                point, in: bounds, direction: direction, revealed: revealed
            )
            guard inside != revealed else { return }
            revealed = inside
            tracker.hovering = inside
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
