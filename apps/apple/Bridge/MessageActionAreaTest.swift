import SwiftUI

/// Exercise the same bubble in both directions and across layout transitions.
@main
struct MessageActionAreaTest {
    static func main() {
        for mine in [false, true] {
            for (count, width) in [(4, 125), (1, 38), (3, 96), (1, 38), (0, 0)] {
                let hidden = MessageActionArea(mine: mine, count: count, revealed: false)
                let shown = MessageActionArea(mine: mine, count: count, revealed: true)
                precondition(hidden.reservedWidth == CGFloat(width) && hidden.reservedWidth == shown.reservedWidth)
                for height in [33, 94, 257] {
                    let text = CGRect(x: 180, y: 12, width: 93, height: height)
                    let slot = CGRect(x: mine ? 180 - width : 273, y: 12, width: width, height: height)
                    let bounds = text.union(slot)
                    let enter = hidden.path(in: bounds)
                    let stay = shown.path(in: bounds)
                    for x in [text.minX + 1, text.midX, text.maxX - 1] {
                        for y in [text.minY + 1, text.midY, text.maxY - 1] {
                            let p = CGPoint(x: x, y: y)
                            precondition(enter.contains(p) && stay.contains(p))
                        }
                    }
                    for x in stride(from: slot.minX + 0.5, to: slot.maxX, by: 1) {
                        for dy: CGFloat in [-17, -15, 0, 15, 17] {
                            let p = CGPoint(x: x, y: slot.midY + dy)
                            precondition(!enter.contains(p))
                            precondition(stay.contains(p) == (abs(dy) < 16))
                        }
                    }
                }
            }
        }
        print("Message action areas passed for both sides, compact and expanded strips, and tall bubbles")
    }
}
