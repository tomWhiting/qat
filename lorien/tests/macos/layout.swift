import CoreGraphics

// Copy the two rectangles before another layout reuses the Rust buffer.
func layout(width: Double, height: Double) -> (work: CGRect, sheet: CGRect)? {
    guard let p = lorien_margin(width, height, 1, 1, 1, 1, 0) else { return nil }
    func rect(_ i: Int) -> CGRect {
        CGRect(x: p[i], y: p[i + 1], width: p[i + 2], height: p[i + 3])
    }
    return (rect(0), rect(4))
}

guard let wide = layout(width: 1280, height: 800),
      let narrow = layout(width: 390, height: 844) else {
    fatalError("Expected both layouts to fit")
}
precondition(wide.work.maxX == wide.sheet.minX && wide.sheet.width > 0)
precondition(narrow.work.maxY == narrow.sheet.minY && narrow.sheet.height > 0)
precondition(layout(width: 0, height: 800) == nil)
print("The writing margin shares the right edge at 1280 and the bottom edge at 390.")
