// Decode a frame of an HEVC-with-alpha file through AVFoundation (the same
// stack Safari uses) and report whether the alpha survived.
//   swift scripts/check_hevc_alpha.swift loader/mark-loader-192.mp4 [seconds]
import AVFoundation
import CoreGraphics
import Foundation

let args = CommandLine.arguments
let url = URL(fileURLWithPath: args[1])
let at = args.count > 2 ? Double(args[2])! : 0.0
let asset = AVURLAsset(url: url)
let sem = DispatchSemaphore(value: 0)
Task {
    do {
        let tracks = try await asset.loadTracks(withMediaType: .video)
        guard let track = tracks.first else { print("no video track"); exit(1) }
        let fmts = try await track.load(.formatDescriptions)
        for f in fmts {
            let ext = CMFormatDescriptionGetExtensions(f) as? [String: Any] ?? [:]
            let codec = CMFormatDescriptionGetMediaSubType(f)
            let fourcc = String(bytes: [UInt8(codec >> 24 & 255), UInt8(codec >> 16 & 255), UInt8(codec >> 8 & 255), UInt8(codec & 255)], encoding: .ascii) ?? "?"
            print("codec \(fourcc); containsAlphaChannel = \(ext["ContainsAlphaChannel"] ?? "absent")")
        }
        let gen = AVAssetImageGenerator(asset: asset)
        gen.requestedTimeToleranceBefore = .zero
        gen.requestedTimeToleranceAfter = .zero
        let (img, _) = try await gen.image(at: CMTime(seconds: at, preferredTimescale: 600))
        let w = img.width, h = img.height
        let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                            space: CGColorSpaceCreateDeviceRGB(),
                            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
        ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
        let p = ctx.data!.bindMemory(to: UInt8.self, capacity: w * h * 4)
        var transparent = 0, opaque = 0
        for i in 0..<(w * h) {
            let a = p[i * 4 + 3]
            if a < 8 { transparent += 1 } else if a > 247 { opaque += 1 }
        }
        print("frame \(w)x\(h) alphaInfo \(img.alphaInfo.rawValue): transparent \(100 * transparent / (w * h))%, opaque \(100 * opaque / (w * h))%")
    } catch {
        print("error: \(error)")
    }
    sem.signal()
}
sem.wait()
