import AppKit
import ScreenCaptureKit
import AVFoundation
import UniformTypeIdentifiers
import VisionKit
import ImageIO

// Sample the finalized movie using the system decoder. No command-line encoder.
private func gif(_ source:String,_ destination:String)->Bool {
    let asset=AVURLAsset(url:URL(fileURLWithPath:source))
    let seconds=asset.duration.seconds
    guard seconds.isFinite,seconds>0,!FileManager.default.fileExists(atPath:destination) else{return false}
    let frames=max(1,Int(ceil(seconds*12)))
    let reader=AVAssetImageGenerator(asset:asset)
    reader.appliesPreferredTrackTransform=true
    reader.maximumSize=CGSize(width:1280,height:1280)
    reader.requestedTimeToleranceAfter = .zero
    reader.requestedTimeToleranceBefore = .zero
    guard let out=CGImageDestinationCreateWithURL(URL(fileURLWithPath:destination) as CFURL,UTType.gif.identifier as CFString,frames,nil) else{return false}
    CGImageDestinationSetProperties(out,[kCGImagePropertyGIFDictionary:[kCGImagePropertyGIFLoopCount:0]] as CFDictionary)
    for i in 0..<frames {
        let ok=autoreleasepool { () -> Bool in
            let t=CMTime(value:Int64(i),timescale:12)
            guard let frame=try? reader.copyCGImage(at:t,actualTime:nil) else{return false}
            let delay=Double(((i+1)*100/12)-(i*100/12))/100
            CGImageDestinationAddImage(out,frame,[kCGImagePropertyGIFDictionary:[kCGImagePropertyGIFDelayTime:delay]] as CFDictionary)
            return true
        }
        if !ok {return false}
    }
    return CGImageDestinationFinalize(out)
}
@_cdecl("convert_gif") func convertGif(_ src:UnsafePointer<CChar>,_ dst:UnsafePointer<CChar>)->Bool {
    gif(String(cString:src),String(cString:dst))
}

@_cdecl("test_features") @MainActor func testFeatures()->Int32 {
    guard RecordingOutline.check() else {return 12}
    let ctx=CGContext(data:nil,width:640,height:420,bitsPerComponent:8,bytesPerRow:0,space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:0x2002)!
    ctx.setFillColor(NSColor.white.cgColor);ctx.fill(CGRect(x:0,y:0,width:640,height:420))
    for row in 0..<420 {
        ctx.setFillColor(NSColor.black.cgColor)
        ctx.fill(CGRect(x:(row*row*13)%590,y:row,width:45,height:1))
    }
    let page=ctx.makeImage()!
    let a=Page(page.cropping(to:CGRect(x:0,y:0,width:640,height:300))!)!
    let b=Page(page.cropping(to:CGRect(x:0,y:120,width:640,height:300))!)!
    print("forward",a.bytes.suffix(180*640*4)==b.bytes.prefix(180*640*4),"reverse",a.bytes.prefix(180*640*4)==b.bytes.suffix(180*640*4))
    guard a.delta(b)==120 else{print("delta",a.delta(b));return 6}
    var joined=a.bytes;b.merge(&joined,by:120)
    guard joined==Page(page)!.bytes,let photo=a.result(joined),photo.size.height==420 else{return 7}
    print("stitch: 640x420 byte match")
    let img=NSImage(size:NSSize(width:620,height:135))
    img.lockFocus()
    NSColor.white.setFill();NSRect(origin:.zero,size:img.size).fill()
    ("HELLO 12345" as NSString).draw(at:NSPoint(x:30,y:32),withAttributes:[.font:NSFont.systemFont(ofSize:56),.foregroundColor:NSColor.black])
    img.unlockFocus()
    var result:Int32 = -1
    Task {
        do {
            let analysis=try await ImageAnalyzer().analyze(img,orientation:.up,configuration:.init([.text]))
            print("OCR:",analysis.transcript)
            guard testSelection(img,analysis) else{result=10;return}
            if let input=ProcessInfo.processInfo.environment["PINLITE_FIXTURE"] {
                let out=URL(fileURLWithPath:input).deletingLastPathComponent().appendingPathComponent("bridge.gif")
                guard gif(input,out.path) else{result=11;return}
                print("AVFoundation GIF OK")
            }
            let translated=await localTranslation("Good morning")
            print("Local translation:",translated ?? "system panel fallback")
            result=analysis.transcript.contains("12345") ? 0:8
        }catch{print(error);result=9}
    }
    let end=Date().addingTimeInterval(18)
    while result == -1 && Date()<end {RunLoop.main.run(until:Date().addingTimeInterval(0.05))}
    return result
}

@_silgen_name("scroll_offset") private func shift(_ a:UnsafeRawPointer,_ b:UnsafeRawPointer,_ w:Int,_ h:Int)->Int32
@_silgen_name("media_status") private func status(_ s:UnsafePointer<CChar>)
@_silgen_name("media_pin") private func presentPin(_ image:UnsafeRawPointer)
private struct Page {
    let w:Int,h:Int
    var bytes:Data
    init?(_ image:CGImage) {
        let width=image.width,height=image.height
        w=width;h=height
        var data=Data(count:w*h*4)
        let ok=data.withUnsafeMutableBytes { buffer -> Bool in
            guard let c=CGContext(data:buffer.baseAddress,width:width,height:height,bitsPerComponent:8,bytesPerRow:width*4,space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:0x2002) else{return false}
            c.draw(image,in:CGRect(x:0,y:0,width:width,height:height));return true
        }
        guard ok else{return nil}; bytes=data
    }
    func delta(_ next:Page)->Int {
        guard w==next.w,h==next.h else{return -1}
        if bytes==next.bytes {return 0}
        return bytes.withUnsafeBytes { a in next.bytes.withUnsafeBytes { b in Int(shift(a.baseAddress!,b.baseAddress!,w,h)) } }
    }
    // Join inside the overlap. Retain the first header and the newest footer.
    func merge(_ data:inout Data,by d:Int) {
        let seam=(h-d)/2
        let replace=(h-d-seam)*w*4
        data.replaceSubrange((data.count-replace)..<data.count,with:bytes.dropFirst(seam*w*4))
    }
    func result(_ data:Data)->NSImage? {
        let height=data.count/(4*w)
        guard let p=CGDataProvider(data:data as CFData),let cg=CGImage(width:w,height:height,bitsPerComponent:8,bitsPerPixel:32,bytesPerRow:w*4,space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:CGBitmapInfo(rawValue:0x2002),provider:p,decode:nil,shouldInterpolate:true,intent:.defaultIntent) else{return nil}
        return NSImage(cgImage:cg,size:.zero)
    }
}
@MainActor private final class OutlineView:NSView {
    var live=false {didSet{needsDisplay=true}}
    override func draw(_ dirty:NSRect){
        let color = live ? NSColor(srgbRed:1,green:0.09,blue:0.17,alpha:1) : NSColor(srgbRed:1,green:0.55,blue:0,alpha:1)
        color.setFill()
        let path=NSBezierPath(rect:bounds)
        path.appendRect(bounds.insetBy(dx:4,dy:4))
        path.windingRule = .evenOdd
        path.fill()
    }
    // Render only our own vector paths into an empty bitmap.
    func checkPixels()->Bool {
        let b=NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:288,pixelsHigh:168,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current=NSGraphicsContext(bitmapImageRep:b)
        NSColor.clear.setFill();bounds.fill(using:.copy);draw(bounds)
        NSGraphicsContext.restoreGraphicsState()
        guard let c=b.colorAt(x:2,y:80)?.usingColorSpace(.sRGB) else{return false}
        print("Outline sRGB",c.redComponent,c.greenComponent,c.blueComponent)
        return c.redComponent>0.9 && (live ? c.greenComponent<0.2:c.greenComponent>0.4) && b.colorAt(x:100,y:80)?.alphaComponent==0
    }
}
// ScreenCaptureKit uses the display's top left, AppKit uses global bottom left.
@MainActor private final class RecordingOutline:NSPanel {
    static let margin:CGFloat = 4
    static func frameFor(_ rect:CGRect, on display:CGRect)->CGRect {
        CGRect(x:display.minX+rect.minX,y:display.maxY-rect.maxY,
               width:rect.width,height:rect.height).insetBy(dx:-margin,dy:-margin)
    }
    override var canBecomeKey:Bool {false}
    override var canBecomeMain:Bool {false}
    private let ring=OutlineView()
    init(_ rect:CGRect,on display:CGRect) {
        let frame=Self.frameFor(rect,on:display)
        super.init(contentRect:frame,styleMask:[.borderless,.nonactivatingPanel],backing:.buffered,defer:false)
        isReleasedWhenClosed=false
        isOpaque=false; backgroundColor = .clear; hasShadow=false
        ignoresMouseEvents=true; hidesOnDeactivate=false; level = .statusBar
        collectionBehavior=[.canJoinAllSpaces,.fullScreenAuxiliary,.ignoresCycle,.stationary]
        setFrame(frame,display:false)
        ring.frame=NSRect(origin:.zero,size:frame.size)
        contentView=ring
    }
    func recording(){ring.live=true;ring.displayIfNeeded()}
    static func check()->Bool {
        let r=CGRect(x:30,y:70,width:280,height:160)
        guard frameFor(r,on:CGRect(x:-1440,y:100,width:1440,height:900)).insetBy(dx:4,dy:4)==CGRect(x:-1410,y:770,width:280,height:160),
              let screen=NSScreen.main else{return false}
        let w=RecordingOutline(r,on:screen.frame)
        w.orderFrontRegardless()
        let before=w.ring.checkPixels()
        w.recording()
        RunLoop.main.run(until:Date().addingTimeInterval(0.35))
        let pass=w.isVisible && w.ignoresMouseEvents && !w.isKeyWindow && w.frame==frameFor(r,on:screen.frame) && before && w.ring.checkPixels()
        w.close()
        print("Recording outline: visible, click-through, color, geometry, removal",pass && !w.isVisible)
        return pass && !w.isVisible && Session.checkManual(screen,r)
    }
}
@MainActor private final class Selector:NSWindow {
    override var canBecomeKey:Bool {true}
}
@MainActor private final class Drag:NSView {
    var start:NSPoint?
    var rect=NSRect.zero
    var label=""
    override var acceptsFirstResponder:Bool {true}
    override func resetCursorRects(){addCursorRect(bounds,cursor:.crosshair)}
    override func draw(_ dirty:NSRect){
        NSColor.black.withAlphaComponent(0.32).setFill();bounds.fill()
        NSColor.clear.setFill();rect.fill(using:.copy)
        NSColor.systemTeal.setStroke();NSBezierPath(rect:rect).stroke()
        let text="  \(label)    拖动选择区域   ·   Esc 取消   ·   ⌃⌥S 完成    \(Int(rect.width)) × \(Int(rect.height))  " as NSString
        let style:[NSAttributedString.Key:Any]=[.foregroundColor:NSColor.white,.backgroundColor:NSColor.black.withAlphaComponent(0.75),.font:NSFont.systemFont(ofSize:16,weight:.medium)]
        text.draw(at:NSPoint(x:(bounds.width-text.size(withAttributes:style).width)/2,y:bounds.height-90),withAttributes:style)
    }
    override func mouseDown(with e:NSEvent){start=e.locationInWindow}
    override func mouseDragged(with e:NSEvent){
        guard let s=start else{return};let p=e.locationInWindow
        rect=NSRect(x:min(s.x,p.x),y:min(s.y,p.y),width:abs(s.x-p.x),height:abs(s.y-p.y)).integral.intersection(bounds)
        needsDisplay=true
    }
    override func mouseUp(with e:NSEvent){
        mouseDragged(with:e)
        guard rect.width>=48,rect.height>=48,let screen=window?.screen else{NSSound.beep();return}
        current?.select(screen,CGRect(x:rect.minX,y:bounds.height-rect.maxY,width:rect.width,height:rect.height))
    }
    override func keyDown(with e:NSEvent){if e.keyCode==53 {current?.stop()}}
}
@MainActor private var current:Session?
@MainActor private final class Session:NSObject,SCRecordingOutputDelegate,SCStreamDelegate {
    let mode:Int
    var selectors=[Selector]()
    var strip:NSPanel?
    func preview(_ rect:CGRect,on screen:NSScreen){
        let r=RecordingOutline.frameFor(rect,on:screen.frame)
        let safe=screen.visibleFrame
        let left=r.minX-safe.minX,right=safe.maxX-r.maxX
        let width=min(192,max(90,max(left,right)-12))
        let height=min(410,safe.height-20)
        let x=right>=left ? min(r.maxX+6,safe.maxX-width-4):max(safe.minX+4,r.minX-width-6)
        let y=max(safe.minY+4,min(safe.maxY-height-4,r.maxY-height))
        let panel=NSPanel(contentRect:NSRect(x:x,y:y,width:width,height:height),styleMask:[.borderless,.nonactivatingPanel],backing:.buffered,defer:false)
        panel.level = .statusBar;panel.ignoresMouseEvents=true;panel.hidesOnDeactivate=false;panel.isReleasedWhenClosed=false
        panel.collectionBehavior=[.canJoinAllSpaces,.fullScreenAuxiliary]
        panel.backgroundColor = .darkGray
        let view=NSImageView(frame:panel.contentView!.bounds)
        view.imageScaling = .scaleProportionallyUpOrDown
        panel.contentView=view;strip=panel;panel.orderFrontRegardless()
    }
    func updatePreview(_ width:Int){
        guard let view=strip?.contentView as? NSImageView else{return}
        let height=combined.count/(width*4)
        let scale=min(1,368.0/Double(width),800.0/Double(height))
        let w=max(1,Int(Double(width)*scale)),h=max(1,Int(Double(height)*scale))
        guard let c=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:0x2002),let out=c.data?.assumingMemoryBound(to:UInt32.self) else{return}
        combined.withUnsafeBytes { raw in
            let bytes=raw.bindMemory(to:UInt32.self)
            for y in 0..<h {
                let row=y*(height-1)/max(1,h-1)*width
                for x in 0..<w {out[y*w+x]=bytes[row+x*(width-1)/max(1,w-1)]}
            }
        }
        if let image=c.makeImage(){view.image=NSImage(cgImage:image,size:.zero)}
    }
    var outline:RecordingOutline?
    var controls:NSPanel?
    var pending:(NSScreen,CGRect)?
    func hideOutline(){strip?.close();strip=nil;pending=nil;controls?.close();controls=nil;outline?.close();outline=nil}
    func waitForStart(_ screen:NSScreen,_ rect:CGRect){
        pending=(screen,rect)
        let area=RecordingOutline.frameFor(rect,on:screen.frame)
        let visible=screen.visibleFrame
        let x=min(max(visible.minX,area.midX-120),visible.maxX-240)
        let y=area.minY-56>=visible.minY ? area.minY-56 : min(area.maxY+6,visible.maxY-50)
        let panel=NSPanel(contentRect:NSRect(x:x,y:y,width:240,height:50),styleMask:[.borderless,.nonactivatingPanel],backing:.buffered,defer:false)
        panel.isReleasedWhenClosed=false;panel.hidesOnDeactivate=false;panel.level = .popUpMenu
        panel.collectionBehavior=[.canJoinAllSpaces,.fullScreenAuxiliary]
        panel.isOpaque=false;panel.backgroundColor = .clear;panel.isMovableByWindowBackground=true
        let start=NSButton(title:"开始录制  ⌃⌥R",target:self,action:#selector(startVideo))
        start.bezelColor = .systemOrange
        let cancel=NSButton(title:"取消",target:self,action:#selector(cancelVideo))
        let bar=NSStackView(views:[start,cancel]);bar.orientation = .horizontal;bar.spacing=10
        bar.distribution = .gravityAreas
        bar.edgeInsets=NSEdgeInsets(top:8,left:12,bottom:8,right:12)
        bar.wantsLayer=true;bar.layer?.backgroundColor=NSColor.windowBackgroundColor.cgColor;bar.layer?.cornerRadius=12
        panel.contentView=bar;controls=panel;panel.orderFrontRegardless()
    }
    @objc func cancelVideo(){stop()}
    @objc func startVideo(){
        guard let (screen,rect)=pending,!stopping else{return}
        pending=nil;controls?.close();controls=nil
        beginCapture(screen,rect)
    }
    static func checkManual(_ screen:NSScreen,_ rect:CGRect)->Bool {
        let s=Session(1)
        s.waitForStart(screen,rect)
        let ready=s.controls?.isVisible==true && s.pending != nil && s.stream==nil && s.task==nil
        s.cancelVideo()
        print("Manual wait without capture, cancel",ready && s.controls==nil && s.pending==nil)
        return ready && s.controls==nil && s.pending==nil
    }
    var stream:SCStream?
    var recorder:SCRecordingOutput?
    var folder:URL?
    var task:Task<Void,Never>?
    var last:Page?
    var combined=Data()
    var count=0
    var scrollReady=false
    var stopping=false
    var started=false
    var pendingStop=false
    var exporting=false
    var previous:NSRunningApplication?
    init(_ m:Int){mode=m}
    func begin(){
        previous=NSWorkspace.shared.frontmostApplication
        status("框选")
        for s in NSScreen.screens{
            let w=Selector(contentRect:s.frame,styleMask:.borderless,backing:.buffered,defer:false,screen:s)
            w.setFrame(s.frame,display:false);w.level = .screenSaver;w.isOpaque=false;w.backgroundColor = .clear
            w.isReleasedWhenClosed=false;w.collectionBehavior=[.canJoinAllSpaces,.fullScreenAuxiliary]
            let v=Drag(frame:NSRect(origin:.zero,size:s.frame.size));v.label=["GIF · 松手即录","视频 · 框选后手动开始","长截图 · 框选后缓慢向下滚动"][mode]
            w.contentView=v;w.makeFirstResponder(v);selectors.append(w);w.orderFrontRegardless()
        }
        NSApp.activate(ignoringOtherApps:true);selectors.first?.makeKey()
    }
    func clear(){for w in selectors{w.close()};selectors.removeAll()}
    func finish(_ message:String?=nil){
        guard current === self else{return}
        hideOutline();clear();task?.cancel();task=nil;stream=nil;recorder=nil
        current=nil;status("")
        if let message {let a=NSAlert();a.messageText=message;NSApp.activate(ignoringOtherApps:true);a.runModal()}
    }
    func select(_ screen:NSScreen,_ rect:CGRect){
        guard !selectors.isEmpty else{return}
        clear();previous?.activate(options:[])
        outline=RecordingOutline(rect,on:screen.frame)
        outline?.orderFrontRegardless()
        if mode==2 {preview(rect,on:screen)}
        if mode==1 {status("待录制");waitForStart(screen,rect);return}
        beginCapture(screen,rect)
    }
    func beginCapture(_ screen:NSScreen,_ rect:CGRect){
        let id=(screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value
        status("启动中")
        task=Task{
            do{
                if mode != 0 {try await Task.sleep(nanoseconds:150_000_000)}
                try Task.checkCancellation()
                let content=try await SCShareableContent.excludingDesktopWindows(false,onScreenWindowsOnly:true)
                guard current === self,let display=content.displays.first(where:{$0.displayID==id}) else{finish("找不到所选显示器");return}
                let borderID=outline?.windowNumber
                let previewID=strip?.windowNumber
                let excluded=content.windows.filter { Int($0.windowID)==borderID || Int($0.windowID)==previewID }
                if let id=previewID,!excluded.contains(where:{Int($0.windowID)==id}){strip?.close();strip=nil}
                let filter=SCContentFilter(display:display,excludingWindows:excluded)
                let config=SCStreamConfiguration()
                config.sourceRect=rect
                let scale=min(screen.backingScaleFactor,(mode==2 ? 4096.0:3840.0)/max(rect.width,rect.height),mode==2 ? 4:sqrt(8294400/(rect.width*rect.height)))
                config.width=Int(rect.width*scale)/2*2;config.height=Int(rect.height*scale)/2*2
                config.showsCursor=mode != 2;config.capturesAudio=false
                config.minimumFrameInterval=CMTime(value:1,timescale:mode==0 ? 12:30)
                if mode==2 {
                    scrollReady=true
                    while !Task.isCancelled {
                        let finalFrame=stopping
                        let img=try await SCScreenshotManager.captureImage(contentFilter:filter,configuration:config)
                        guard current === self,let page=Page(img) else{finish("无法读取选区");return}
                        if !add(page) || finalFrame {completeScroll();return}
                        if !stopping {try await Task.sleep(nanoseconds:180_000_000)}
                    }
                } else {
                    let dir=FileManager.default.temporaryDirectory.appendingPathComponent("PinLite-"+UUID().uuidString)
                    try FileManager.default.createDirectory(at:dir,withIntermediateDirectories:false,attributes:[.posixPermissions:0o700])
                    folder=dir
                    let out=SCRecordingOutputConfiguration()
                    out.outputURL=dir.appendingPathComponent("capture.mp4");out.outputFileType = .mp4;out.videoCodecType = .h264
                    let rec=SCRecordingOutput(configuration:out,delegate:self)
                    let s=SCStream(filter:filter,configuration:config,delegate:self)
                    stream=s;recorder=rec
                    try s.addRecordingOutput(rec)
                    try await s.startCapture()
                    started=true
                    if pendingStop {stop()}
                }
            }catch is CancellationError {} catch {if mode==2 && last != nil {completeScroll();return};finish("采集失败。请检查屏幕录制权限。\n"+error.localizedDescription)}
        }
    }
    func add(_ page:Page)->Bool {
        if let last {
            let d=last.delta(page)
            if d<0 {status("未拼接，请回滚少许");return true}
            if d==0 {return true}
            if combined.count+page.w*d*4>240_000_000 {return false}
            page.merge(&combined,by:d)
        }else{combined=page.bytes;outline?.recording()}
        updatePreview(page.w)
        last=page;count+=1;status("长图 \(count) · \(combined.count/(4*page.w)) px")
        return true
    }
    func completeScroll(){
        hideOutline()
        if let img=last?.result(combined){presentPin(Unmanaged.passUnretained(img).toOpaque())}
        finish()
    }
    func stop(){
        guard !stopping else{return}
        if stream != nil && !started {pendingStop=true;status("停止中");return}
        stopping=true
        if mode==2 && scrollReady {status("正在完成长图");return}
        hideOutline()
        if let s=stream {
            status("保存中")
            Task{do{try await s.stopCapture()}catch{if !exporting{finish(error.localizedDescription)}}}
        }else{
            if let img=last?.result(combined){presentPin(Unmanaged.passUnretained(img).toOpaque())}
            finish()
        }
    }
    nonisolated func recordingOutputDidStartRecording(_ recordingOutput:SCRecordingOutput){
        Task{@MainActor in
            guard current === self,!self.stopping,!self.pendingStop else{return}
            self.outline?.recording()
            status(self.mode==0 ? "● GIF":"● MP4")
        }
    }
    nonisolated func recordingOutput(_ recordingOutput:SCRecordingOutput,didFailWithError error:Error){
        Task{@MainActor in self.finish(error.localizedDescription)}
    }
    nonisolated func stream(_ stream:SCStream,didStopWithError error:Error){
        Task{@MainActor in if !self.stopping {self.finish(error.localizedDescription)}}
    }
    nonisolated func recordingOutputDidFinishRecording(_ recordingOutput:SCRecordingOutput){
        Task{@MainActor in await self.export()}
    }
    func export() async {
        guard !exporting,current === self,let folder else{return}
        exporting=true;stopping=true;hideOutline()
        let mp4=folder.appendingPathComponent("capture.mp4")
        var file=mp4
        if mode==0 {
            status("转换中")
            let target=folder.appendingPathComponent("capture.gif")
            let ok=await Task.detached { gif(mp4.path,target.path) }.value
            if ok {file=target} else {let a=NSAlert();a.messageText="GIF 转换失败，可保存原始 MP4";a.runModal()}
        }
        status("保存")
        NSApp.activate(ignoringOtherApps:true)
        let panel=NSSavePanel();panel.level=NSWindow.Level(rawValue:NSWindow.Level.floating.rawValue+3)
        panel.allowedContentTypes=file.pathExtension=="gif" ? [.gif]:[.mpeg4Movie]
        panel.nameFieldStringValue="PinLite-\(Int(Date().timeIntervalSince1970))."+file.pathExtension
        while true {
            if panel.runModal() == .OK,let dest=panel.url {
                do {
                    let fm=FileManager.default
                    if fm.fileExists(atPath:dest.path) {_ = try fm.replaceItemAt(dest,withItemAt:file)}
                    else {try fm.moveItem(at: file,to:dest)}
                    break
                }catch{let a=NSAlert(error:error);a.runModal();continue}
            }
            let a=NSAlert();a.messageText="放弃这段录制？";a.addButton(withTitle:"返回保存");a.addButton(withTitle:"放弃")
            if a.runModal() == .alertSecondButtonReturn {break}
        }
        try? FileManager.default.removeItem(at:folder)
        finish()
    }
}
@_cdecl("media_action") @MainActor func mediaAction(_ mode:Int32){
    if mode==3 {current?.stop();return}
    if mode==1,current?.pending != nil {current?.startVideo();return}
    guard current==nil else{NSSound.beep();return}
    current=Session(Int(mode));current?.begin()
}
