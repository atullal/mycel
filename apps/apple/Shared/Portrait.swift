import SwiftUI
import ImageIO

struct Portrait: View {
    let index: Int
    var size: CGFloat = 48

    init(key: String, size: CGFloat = 48) {
        let sum = key.utf8.reduce(UInt32(2166136261)) { ($0 ^ UInt32($1)) &* 16777619 }
        self.index = Int(sum % 7)
        self.size = size
    }

    init(index: Int, size: CGFloat) { self.index = index; self.size = size }
    private static let images: [CGImage?] = (0..<7).map { index in
        guard let url = Bundle.main.url(forResource: "portrait\(index)", withExtension: "png"),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(source, 0, nil)
    }

    var body: some View {
        if let image = Self.images[index] {
            Image(decorative: image, scale: 1).resizable().interpolation(.high)
                .frame(width: size, height: size).clipShape(Circle())
        }
    }
}

struct FirstChatArt: View {
    var body: some View {
        ZStack {
            Portrait(index: 0, size: 62).offset(x: -21, y: -8)
            Portrait(index: 2, size: 55).offset(x: 22, y: 10)
        }.frame(width: 110, height: 85).accessibilityHidden(true)
    }
}
