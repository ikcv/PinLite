import AppKit
let folder=FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString+".iconset")
try FileManager.default.createDirectory(at:folder,withIntermediateDirectories:true)
func png(_ n:Int)->Data{
 let b=NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:n,pixelsHigh:n,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
 NSGraphicsContext.saveGraphicsState()
 NSGraphicsContext.current=NSGraphicsContext(bitmapImageRep:b)
 let g=NSGraphicsContext.current!.cgContext
 g.scaleBy(x:CGFloat(n)/100,y:CGFloat(n)/100)
 let bg=NSBezierPath(roundedRect:NSRect(x:5,y:5,width:90,height:90),xRadius:21,yRadius:21)
 NSGradient(starting:NSColor(srgbRed:0.09,green:0.73,blue:0.99,alpha:1),ending:NSColor(srgbRed:0.03,green:0.26,blue:0.88,alpha:1))!.draw(in:bg,angle:-90)
 g.translateBy(x:50,y:50);g.rotate(by:-CGFloat.pi/4)
 NSColor.white.setFill()
 NSBezierPath(roundedRect:NSRect(x:-17,y:20,width:34,height:9),xRadius:4.5,yRadius:4.5).fill()
 let shaft=NSBezierPath()
 shaft.move(to:NSPoint(x:-11,y:22))
 for (x,y) in [(11,22),(12,3),(21,-6),(21,-10),(3,-10),(1,-36),(0,-38),(-2,-36),(-3,-10),(-21,-10),(-21,-6),(-12,3)] {shaft.line(to:NSPoint(x:x,y:y))}
 shaft.close();shaft.fill()
 NSGraphicsContext.restoreGraphicsState()
 return b.representation(using:.png,properties:[:])!
}
for n in [16,32,128,256,512]{
 for scale in [1,2]{
  try png(n*scale).write(to:folder.appendingPathComponent("icon_\(n)x\(n)"+(scale==2 ? "@2x":"")+".png"))
 }
}
let proc=Process();proc.executableURL=URL(fileURLWithPath:"/usr/bin/iconutil");proc.arguments=["-c","icns",folder.path,"-o","assets/PinLite.icns"];try proc.run();proc.waitUntilExit();precondition(proc.terminationStatus==0)
let sizes=[16,24,32,48,64,128,256]
var ico=Data([0,0,1,0,UInt8(sizes.count),0]),payload=Data()
func word(_ n:Int)->Data{withUnsafeBytes(of:UInt32(n).littleEndian){Data($0)}}
for n in sizes{
 let data=png(n),d=UInt8(n%256)
 ico.append(contentsOf:[d,d,0,0,1,0,32,0]);ico.append(word(data.count));ico.append(word(6+16*sizes.count+payload.count));payload.append(data)
 if n==32{try data.write(to:URL(fileURLWithPath:"assets/pin.png"))}
}
try (ico+payload).write(to:URL(fileURLWithPath:"assets/PinLite.ico"))
try FileManager.default.removeItem(at:folder)
