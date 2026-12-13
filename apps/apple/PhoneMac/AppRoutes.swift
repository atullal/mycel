import SwiftUI

// Entry points shared between parts of the app. Each is owned by one file;
// these stubs exist so the shell can link to them before they are built.
// Replace a stub by deleting it here and defining the real view in its own file.

/// Minimum sheet size on macOS (shared by every remaining sheet).
struct SheetDimensions: ViewModifier {
    func body(content: Content) -> some View {
        #if os(macOS)
        content.frame(minWidth: 350, minHeight: 350)
        #else
        content
        #endif
    }
}
