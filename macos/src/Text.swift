import AppKit
import SwiftUI
import VisionKit
import Translation
import NaturalLanguage

func localTranslation(_ text:String) async -> String? {
    guard #available(macOS 26.0, *) else {return nil}
    let language=NLLanguageRecognizer.dominantLanguage(for:text)
    let chinese=language == .simplifiedChinese || language == .traditionalChinese
    guard chinese || language == .english else{return nil}
    let en=Locale.Language(identifier:"en"),zh=Locale.Language(identifier:"zh-Hans")
    let src=chinese ? zh:en, dst=chinese ? en:zh
    guard await LanguageAvailability().status(from:src,to:dst) == .installed else{return nil}
    let session=TranslationSession(installedSource:src,target:dst)
    return try? await session.translate(text).targetText
}

private struct TranslateButton: View {
    let selection: () -> String
    var auto = false
    @State private var text = ""
    @State private var showing = false
    @State private var answer = ""
    @State private var busy = false
    @State private var output = false
    func run() {
        let input=selection()
        guard !busy,!input.isEmpty else{return}
        text=input;busy=true
        Task { @MainActor in
            if let translated=await localTranslation(input) {
                answer=translated;output=true
            } else { showing=true }
            busy=false
        }
    }
    var body: some View {
        Button(busy ? "翻译中…" : "翻译", systemImage: "translate",action:run)
        .disabled(busy)
        .onChange(of:auto,initial:true) { _,on in if on { run() } }
        .popover(isPresented:$output) {
            VStack(alignment:.leading,spacing:12) {
                Text("本机翻译").font(.headline)
                ScrollView { Text(answer).textSelection(.enabled).frame(maxWidth:.infinity,alignment:.leading) }
                HStack {
                    Button("其他语言"){ output=false;DispatchQueue.main.asyncAfter(deadline:.now()+0.3){showing=true} }
                    Spacer()
                    Button("复制译文"){let p=NSPasteboard.general;p.clearContents();p.setString(answer,forType:.string);output=false}
                }
            }.padding().frame(width:360,height:220)
        }.translationPresentation(isPresented: $showing, text: text)
    }
}

// Letterboxing belongs to the container, never to the OCR coordinate space.
@MainActor private final class TextPreview: NSView {
    var zoom:CGFloat=1
    var offset=NSPoint.zero
    func magnify(_ factor:CGFloat,at point:NSPoint){
        let next=max(0.25,min(12,zoom*factor))
        let f=next/zoom
        offset.x=(point.x-bounds.midX)*(1-f)+offset.x*f
        offset.y=(point.y-bounds.midY)*(1-f)+offset.y*f
        zoom=next;needsLayout=true;layoutSubtreeIfNeeded()
    }
    let photo = NSImageView()
    let live = ImageAnalysisOverlayView()
    override init(frame: NSRect) {
        super.init(frame: frame)
        clipsToBounds=true
        photo.imageScaling = .scaleAxesIndependently
        addSubview(photo)
        addSubview(live)
        live.trackingImageView = photo
    }
    required init?(coder: NSCoder) { fatalError("Programmatic view") }
    override func layout() {
        super.layout()
        guard let size = photo.image?.size, size.width > 0, size.height > 0 else { return }
        let fitWidth = bounds.width * size.height <= bounds.height * size.width
        let w = fitWidth ? bounds.width : bounds.height * size.width / size.height
        let h = fitWidth ? bounds.width * size.height / size.width : bounds.height
        let dx=max(0,(w*zoom-bounds.width)/2),dy=max(0,(h*zoom-bounds.height)/2)
        offset.x=min(dx,max(-dx,offset.x));offset.y=min(dy,max(-dy,offset.y))
        let rect=NSRect(x:bounds.midX+offset.x-w*zoom/2,y:bounds.midY+offset.y-h*zoom/2,width:w*zoom,height:h*zoom)
        photo.frame = rect
        live.frame = rect
        live.setContentsRectNeedsUpdate()
    }
}

@MainActor private final class ReaderWindow:NSWindow {
    weak var preview:TextPreview?
    override func sendEvent(_ event:NSEvent){
        if let v=preview,event.type == .scrollWheel || event.type == .rightMouseDown {
            let pt=v.convert(event.locationInWindow,from:nil)
            if v.bounds.contains(pt){
                if event.type == .rightMouseDown {v.offset = .zero;v.magnify(1/v.zoom,at:NSPoint(x:v.bounds.midX,y:v.bounds.midY))}
                else {v.magnify(exp(event.scrollingDeltaY*(event.hasPreciseScrollingDeltas ? 0.006:0.10)),at:pt)}
                return
            }
        }
        super.sendEvent(event)
    }
}
@MainActor private var readers: [TextReader] = []
@MainActor private final class TextReader: NSObject, NSWindowDelegate, ImageAnalysisOverlayViewDelegate, NSTextViewDelegate {
    let window = ReaderWindow(contentRect: NSRect(x:0,y:0,width:860,height:520), styleMask:[.titled,.closable,.resizable,.miniaturizable],backing:.buffered,defer:false)
    let preview = TextPreview(frame: .zero)
    var live: ImageAnalysisOverlayView { preview.live }
    let editor = NSTextView()
    let hint = NSTextField(labelWithString:"正在识别…")
    var fromPhoto = false
    var task: Task<Void,Never>?
    func value() -> String {
        if fromPhoto && !live.selectedText.isEmpty { return live.selectedText }
        let r = editor.selectedRange()
        return r.length > 0 ? (editor.string as NSString).substring(with:r) : editor.string
    }
    func textSelectionDidChange(_ overlayView: ImageAnalysisOverlayView) {
        fromPhoto = !overlayView.selectedText.isEmpty
        updateHint()
    }
    func textViewDidChangeSelection(_ notification: Notification) { fromPhoto = false; updateHint() }
    func updateHint() {
        hint.stringValue = fromPhoto ? "已选图中文字" : (editor.selectedRange().length > 0 ? "已选部分文字" : "未选中时使用全文")
    }
    @objc func copyText() {
        let s = value()
        guard !s.isEmpty else { NSSound.beep(); return }
        let p = NSPasteboard.general
        p.clearContents(); p.setString(s,forType:.string)
        hint.stringValue = "已复制 \(s.count) 个字符"
    }
    func windowWillClose(_ notification: Notification) {
        task?.cancel()
        readers.removeAll { $0 === self }
    }
    func show(_ image:NSImage, translation:Bool,hidden:Bool=false) {
        window.preview=preview;window.delegate = self; window.isReleasedWhenClosed = false
        window.title = "文字识别   ·   在图片或右侧文字中拖选"
        window.level = NSWindow.Level(rawValue:NSWindow.Level.floating.rawValue+1); window.minSize = NSSize(width:780,height:330)
        let v = window.contentView!
        preview.photo.image = image
        live.delegate = self
        live.preferredInteractionTypes = .textSelection
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true; scroll.borderType = .bezelBorder
        editor.isRichText = false; editor.font = .systemFont(ofSize:16)
        editor.textContainerInset = NSSize(width:12,height:12)
        editor.isVerticallyResizable = true; editor.autoresizingMask = [.width]
        editor.textContainer?.widthTracksTextView = true
        editor.delegate = self; scroll.documentView = editor
        let copy = NSButton(title:"复制",target:self,action:#selector(copyText))
        let translate = NSHostingView(rootView:TranslateButton(selection:{ [weak self] in self?.value() ?? "" }))
        hint.textColor = .secondaryLabelColor
        let bar = NSStackView(views:[hint,NSView(),copy,translate])
        bar.orientation = .horizontal; bar.spacing = 10
        for child in [preview,scroll,bar] as [NSView] {
            child.translatesAutoresizingMaskIntoConstraints = false; v.addSubview(child)
        }
        NSLayoutConstraint.activate([
            preview.leftAnchor.constraint(equalTo:v.leftAnchor,constant:14),preview.topAnchor.constraint(equalTo:v.topAnchor,constant:14),
            preview.bottomAnchor.constraint(equalTo:v.bottomAnchor,constant:-14),preview.rightAnchor.constraint(equalTo:v.centerXAnchor,constant:-8),
            scroll.leftAnchor.constraint(equalTo:v.centerXAnchor,constant:8),scroll.rightAnchor.constraint(equalTo:v.rightAnchor,constant:-14),
            scroll.topAnchor.constraint(equalTo:preview.topAnchor),scroll.bottomAnchor.constraint(equalTo:bar.topAnchor,constant:-12),
            bar.leftAnchor.constraint(equalTo:scroll.leftAnchor),bar.rightAnchor.constraint(equalTo:scroll.rightAnchor),
            bar.bottomAnchor.constraint(equalTo:preview.bottomAnchor),bar.heightAnchor.constraint(equalToConstant:32)
        ])
        v.layoutSubtreeIfNeeded()
        if hidden { return }
        window.center(); NSApp.activate(ignoringOtherApps:true); window.makeKeyAndOrderFront(nil)
        task = Task { [weak self] in
            do {
                let result = try await ImageAnalyzer().analyze(image, orientation:.up, configuration:.init([.text]))
                guard let self, !Task.isCancelled else { return }
                live.analysis = result
                live.setContentsRectNeedsUpdate()
                live.selectableItemsHighlighted = true
                editor.string = result.transcript
                editor.setSelectedRange(NSRange(location:0,length:0))
                hint.stringValue = result.transcript.isEmpty ? "未识别到文字，可粘贴文字" : "未选中时使用全文"
                if translation && !result.transcript.isEmpty { translate.rootView = TranslateButton(selection:{[weak self] in self?.value() ?? ""},auto:true) }
            } catch { self?.hint.stringValue = "识别失败，可手动粘贴"; self?.window.title = error.localizedDescription }
        }
    }
}
@MainActor func testSelection(_ image:NSImage,_ analysis:ImageAnalysis)->Bool {
    let reader=TextReader()
    reader.show(image,translation:false,hidden:true)
    reader.live.analysis=analysis
    for size in [NSSize(width:860,height:520), NSSize(width:1400,height:340), NSSize(width:780,height:820)] {
        reader.window.setContentSize(size)
        reader.window.contentView!.layoutSubtreeIfNeeded()
        let view = reader.preview
        let frame = view.photo.frame
        guard frame.width > 0, frame == reader.live.frame,
              abs(frame.midX-view.bounds.midX)<0.51, abs(frame.midY-view.bounds.midY)<0.51,
              abs(frame.height-frame.width*image.size.height/image.size.width)<1,
              reader.live.contentsRect == CGRect(x:0,y:0,width:1,height:1) else {return false}
    }
    let portrait = TextPreview(frame:NSRect(x:0,y:0,width:420,height:490))
    portrait.photo.image = NSImage(size:NSSize(width:200,height:700))
    portrait.layoutSubtreeIfNeeded()
    guard portrait.live.frame == NSRect(x:140,y:0,width:140,height:490),
          portrait.photo.frame == portrait.live.frame else {return false}
    portrait.magnify(2,at:NSPoint(x:210,y:245))
    guard portrait.live.frame==portrait.photo.frame,portrait.photo.frame.width==280 else{return false}
    print("OCR zoom 2x aligned")
    print("OCR overlay: landscape, portrait and resize aligned")
    reader.editor.string=analysis.transcript
    let range=(analysis.transcript as NSString).range(of:"12345")
    guard range.location != NSNotFound else{return false}
    reader.editor.setSelectedRange(range)
    let result=reader.value()
    print("OCR selection:",result,"editor width:",reader.editor.bounds.width)
    reader.window.close()
    return result=="12345" && reader.editor.bounds.width>100
}
@_cdecl("read_image") @MainActor func readImage(_ ptr:UnsafeRawPointer,_ translate:Bool) {
    let r = TextReader(); readers.append(r)
    r.show(Unmanaged<NSImage>.fromOpaque(ptr).takeUnretainedValue(), translation:translate)
}
