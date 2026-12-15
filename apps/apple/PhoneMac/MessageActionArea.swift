#if os(macOS)
import SwiftUI

/// SwiftUI supplies the current bounds, including during an inspector resize.
/// An invisible strip never starts a hover. Once revealed, only the buttons
/// and the bridge across to them extend the bubble's tracking area.
struct MessageActionArea: Shape {
    static let button: CGFloat = 28
    static let spacing: CGFloat = 1
    static let inset: CGFloat = 2
    static let bridge: CGFloat = 6
    static let height = button + 2 * inset

    let mine: Bool
    let count: Int
    let revealed: Bool

    var layoutDirectionBehavior: LayoutDirectionBehavior { .mirrors }

    var reservedWidth: CGFloat {
        guard count > 0 else { return 0 }
        return CGFloat(count) * Self.button + CGFloat(count - 1) * Self.spacing + 2 * Self.inset + Self.bridge
    }

    func path(in rect: CGRect) -> Path {
        let (slot, bubble) = rect.divided(atDistance: reservedWidth, from: mine ? .minXEdge : .maxXEdge)
        var area = Path(bubble)
        if revealed && count > 0 {
            area.addRect(slot.insetBy(dx: 0, dy: max(0, (slot.height - Self.height) / 2)))
        }
        return area
    }
}
#endif
