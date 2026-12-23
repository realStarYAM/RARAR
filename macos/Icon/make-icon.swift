// Prépare le logo fourni par Rodrigue & Adel (logo-original.png), sans modifier le dessin.
//
//   swift make-icon.swift
//
// - ../RARAR/RARAR.icon/Assets/logo.png : image pleine de 1024 px. macOS y découpe lui-même la forme de
//   ses icônes ; un léger agrandissement cache le contour irrégulier du fichier d'origine.
// - ../RARAR/Assets.xcassets/…/Logo.png : le logo détouré proprement, pour l'intérieur de l'app.
import AppKit
import SwiftUI

let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let art = NSBitmapImageRep(data: try! Data(contentsOf: here.appending(path: "logo-original.png")))!.cgImage!
// Zone dessinée dans l'image de 1254 px (origine en haut).
let box = CGRect(x: 20, y: 2, width: 1212, height: 1249)
let srgb = CGColorSpace(name: CGColorSpace.sRGB)!

func render(_ size: Int, opaque: Bool, to url: URL, _ draw: (CGContext, CGFloat) -> Void) {
    let info = opaque ? CGImageAlphaInfo.noneSkipLast : .premultipliedLast
    let c = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                      space: srgb, bitmapInfo: info.rawValue)!
    c.interpolationQuality = .high
    draw(c, CGFloat(size))
    let png = NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!
    try! png.write(to: url)
}

func drawArt(_ c: CGContext, _ s: CGFloat, overscan: CGFloat) {
    let navy = CGColor(srgbRed: 0.047, green: 0.024, blue: 0.255, alpha: 1)
    c.setFillColor(navy)
    c.fill(CGRect(x: 0, y: 0, width: s, height: s))
    let k = s * overscan / box.width
    let bottom = CGFloat(art.height) - box.maxY
    // Deux passages : le fichier d'origine est transparent à 1 %, même au centre.
    for _ in 0..<2 {
        c.draw(art, in: CGRect(x: s / 2 - box.midX * k, y: s / 2 - (bottom + box.height / 2) * k,
                               width: CGFloat(art.width) * k, height: CGFloat(art.height) * k))
    }
}

render(1024, opaque: true, to: here.appending(path: "../RARAR/RARAR.icon/Assets/logo.png")) { c, s in
    drawArt(c, s, overscan: 1.02)
}
render(512, opaque: false, to: here.appending(path: "../RARAR/Assets.xcassets/Logo.imageset/Logo.png")) { c, s in
    let shape = RoundedRectangle(cornerRadius: s * 0.235, style: .continuous)
    c.addPath(shape.path(in: CGRect(x: 0, y: 0, width: s, height: s)).cgPath)
    c.clip()
    drawArt(c, s, overscan: 1.02)
}
