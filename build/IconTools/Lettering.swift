import AppKit
import CoreText
let root = URL(fileURLWithPath:#filePath).deletingLastPathComponent()
func outline(_ text:String, _ font:String, _ x:CGFloat, _ y:CGFloat, _ width:CGFloat, _ height:CGFloat, _ file:String) throws {
    let face = CTFontCreateWithName(font as CFString, 128,nil)
    let line = CTLineCreateWithAttributedString(NSAttributedString(string:text, attributes:[.font:face]))
    let path = CGMutablePath()
    for run in CTLineGetGlyphRuns(line) as! [CTRun] {
        let count = CTRunGetGlyphCount(run)
        var glyphs = [CGGlyph](repeating:0,count:count)
        var positions = [CGPoint](repeating:.zero,count:count)
        CTRunGetGlyphs(run,CFRange(),&glyphs)
        CTRunGetPositions(run,CFRange(),&positions)
        let actual = (CTRunGetAttributes(run) as NSDictionary)[kCTFontAttributeName] as! CTFont
        for i in 0..<count {
            if let p=CTFontCreatePathForGlyph(actual,glyphs[i],nil) {
                path.addPath(p, transform:CGAffineTransform(translationX:positions[i].x,y:positions[i].y))
            }
        }
    }
    let box=path.boundingBoxOfPath
    let scale=min(width/max(box.width,1),height/max(box.height,1))
    var d=""
    path.applyWithBlock { item in
        let el=item.pointee
        func point(_ i:Int)->String {
            let p=el.points[i]
            return String(format:"%.2f %.2f ", x+(file == "Caption" ? (width-box.width*scale)/2 : 0)+(p.x-box.minX)*scale,y+(file == "Caption" ? (height-box.height*scale)/2 : 0)+(box.maxY-p.y)*scale)
        }
        switch el.type {
        case .moveToPoint:d+="M"+point(0)
        case .addLineToPoint:d+="L"+point(0)
        case .addQuadCurveToPoint:d+="Q"+point(0)+point(1)
        case .addCurveToPoint:d+="C"+point(0)+point(1)+point(2)
        case .closeSubpath:d+="Z"
        @unknown default: break
        }
    }
    let ink = file == "Caption" ? "#68B9FF" : "#0088FF"
    let svg = #"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024"><path fill="\#(ink)" d="\#(d)"/></svg>"#
    try svg.write(to:root.appendingPathComponent("../../Mac/Resources/EssayRecording.icon/Assets/\(file).svg"),atomically:true,encoding:.utf8)
}
let caption = try String(contentsOf:root.appendingPathComponent("Caption.txt"),encoding:.utf8).trimmingCharacters(in:.whitespacesAndNewlines)
try outline(caption,"NewYorkSmall-SemiboldItalic",464,636,168,10,"Caption")
