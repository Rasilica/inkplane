// The mark of the editor as the icon of the app. Usage: swift icon.swift <folder.iconset>
import AppKit

let folder = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

/// The shapes of the icon in web/app/index.html, in its box of 32 from the top.
let shapes: [[(CGFloat, CGFloat)]] = [
    [(2, 8), (17, 1), (17, 11), (2, 18)], [(2, 21), (17, 14), (17, 24), (2, 31)], [(20, 13), (30, 8), (30, 25), (20, 30)],
]

/// Apple's grid: a tile of 824 in 1024, so that it lines up with other icons.
func draw(_ size: CGFloat) {
    let unit = size / 1024
    let tile = NSBezierPath(roundedRect: NSRect(x: 100 * unit, y: 100 * unit, width: 824 * unit, height: 824 * unit), xRadius: 185 * unit, yRadius: 185 * unit)
    NSGradient(starting: NSColor(srgbRed: 0.23, green: 0.21, blue: 0.31, alpha: 1), ending: NSColor(srgbRed: 0.10, green: 0.10, blue: 0.13, alpha: 1))!.draw(in: tile, angle: -90)
    let mark = NSBezierPath(), scale = 15.5 * unit
    for shape in shapes {
        for (i, (x, y)) in shape.enumerated() {
            let point = NSPoint(x: size / 2 + (x - 16) * scale, y: size / 2 - (y - 16) * scale)
            if i == 0 { mark.move(to: point) } else { mark.line(to: point) }
        }
        mark.close()
    }
    NSGradient(starting: NSColor(srgbRed: 0.80, green: 0.74, blue: 1, alpha: 1), ending: NSColor(srgbRed: 0.53, green: 0.42, blue: 1, alpha: 1))!.draw(in: mark, angle: -90)
}

for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let size = points * scale
        let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4,
                                      hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
        draw(CGFloat(size))
        let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
        try bitmap.representation(using: .png, properties: [:])!.write(to: folder.appendingPathComponent(name))
    }
}
