// Draws the app icon and the menu bar fish from design/*.svg, on a Mac, from the project folder:
// swift tools/icons.swift && iconutil -c icns -o app/icons/icon.icns target/fishy.iconset
import CoreGraphics
import Foundation
import ImageIO

struct Fish {
    var box = CGRect.zero
    var lines = [CGMutablePath]()
    /// Reads only what these two files hold: M, Q and circles.
    init(_ file: String) {
        let svg = try! String(contentsOfFile: file, encoding: .utf8)
        func all(_ pattern: String, _ text: String) -> [[String]] {
            let r = try! NSRegularExpression(pattern: pattern)
            return r.matches(in: text, range: NSRange(text.startIndex..., in: text)).map { m in
                (1..<m.numberOfRanges).map { String(text[Range(m.range(at: $0), in: text)!]) }
            }
        }
        func numbers(_ text: String) -> [Double] { all("(-?[0-9.]+)", text).map { Double($0[0])! } }
        let b = numbers(all("viewBox=\"([^\"]+)\"", svg)[0][0])
        box = CGRect(x: b[0], y: b[1], width: b[2], height: b[3])
        for d in all("<path d=\"([^\"]+)\"", svg) {
            let path = CGMutablePath()
            for part in all("([MQ])([^MQ]+)", d[0]) {
                let n = numbers(part[1])
                if part[0] == "M" {
                    path.move(to: CGPoint(x: n[0], y: n[1]))
                } else {
                    path.addQuadCurve(to: CGPoint(x: n[2], y: n[3]), control: CGPoint(x: n[0], y: n[1]))
                }
            }
            lines.append(path)
        }
        for c in all("<circle cx=\"([^\"]+)\" cy=\"([^\"]+)\" r=\"([^\"]+)\"", svg).map({ $0.map { Double($0)! } }) {
            let path = CGMutablePath()
            path.addEllipse(in: CGRect(x: c[0] - c[2], y: c[1] - c[2], width: 2 * c[2], height: 2 * c[2]))
            lines.append(path)
        }
    }
    /// In the middle of the picture.
    func draw(_ c: CGContext, width: Double, line: Double = 5) {
        let scale = width / box.width
        c.saveGState()
        c.translateBy(x: Double(c.width) / 2, y: Double(c.height) / 2)
        c.scaleBy(x: scale, y: -scale)
        c.translateBy(x: -box.midX, y: -box.midY)
        c.setLineCap(.round)
        c.setLineJoin(.round)
        c.setLineWidth(line)
        lines.forEach { c.addPath($0) }
        c.strokePath()
        c.restoreGState()
    }
}

func picture(_ w: Int, _ h: Int, _ file: String, _ draw: (CGContext) -> Void) {
    let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    draw(c)
    let out = CGImageDestinationCreateWithURL(URL(fileURLWithPath: file) as CFURL, "public.png" as CFString, 1, nil)!
    CGImageDestinationAddImage(out, c.makeImage()!, nil)
    precondition(CGImageDestinationFinalize(out))
}

let full = Fish("design/fish-full.svg"), small = Fish("design/fish-small.svg")

func icon(_ size: Int, _ file: String) {
    picture(size, size, file) { c in
        let s = Double(size) / 1024
        c.addPath(CGPath(roundedRect: CGRect(x: 100 * s, y: 100 * s, width: 824 * s, height: 824 * s), cornerWidth: 185 * s, cornerHeight: 185 * s, transform: nil))
        c.setFillColor(CGColor(srgbRed: 0, green: 0, blue: 0, alpha: 1))
        c.fillPath()
        c.setStrokeColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
        // Both drawings are equally wide; the small one has fewer and thicker lines.
        (size <= 32 ? small : full).draw(c, width: full.box.width * 5.6 * s)
    }
}
let set = "target/fishy.iconset"
try! FileManager.default.createDirectory(atPath: set, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
    icon(size, "\(set)/icon_\(size)x\(size).png")
    icon(size * 2, "\(set)/icon_\(size)x\(size)@2x.png")
}
icon(1024, "app/icons/icon.png")
icon(32, "app/icons/icon-32.png")
// The menu bar shows it 18 points high, so 44 x 36 pixels are 22 x 18 points on a Retina screen.
picture(44, 36, "app/icons/tray.png") { full.draw($0, width: 44) }
