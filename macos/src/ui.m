#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <Vision/Vision.h>
extern double zoom(double,double);
extern void capture(void);
extern bool save_png(const char*,const void*,size_t);
static NSMutableSet *pins;
static NSStatusItem *item;
extern void media_action(int);
extern int test_features(void);
extern void read_image(const void*,bool);
static NSMenuItem *stopItem,*quitItem;
static BOOL active;
void media_status(const char *text){
 active=*text!=0;
 item.button.title=[NSString stringWithUTF8String:text];
 item.button.image=active?nil:[NSImage imageWithSystemSymbolName:@"pin.fill" accessibilityDescription:@"PinLite"];
 stopItem.hidden=!active;quitItem.hidden=active;
}
static void alert(NSString *message){
 NSAlert *a=[NSAlert new];a.messageText=message;[NSApp activateIgnoringOtherApps:YES];[a runModal];
}
static void copyObject(id obj){
 NSPasteboard *p=NSPasteboard.generalPasteboard;[p clearContents];[p writeObjects:@[obj]];
}
static NSMenuItem *entry(NSMenu *m,NSString *title,id target,SEL action,NSString *key){
 NSMenuItem *e=[m addItemWithTitle:title action:action keyEquivalent:key];e.target=target;return e;
}
@interface Pin:NSPanel
@property(strong) NSImage *original;
@property double magnification;
@end
@implementation Pin
-(BOOL)canBecomeKeyWindow{return YES;}
-(void)close{[super close];[pins removeObject:self];}
-(void)resizeTo:(double)s{
 NSRect r=self.frame;NSSize n=self.original.size;
 n.width*=s;n.height*=s;
 [self setFrame:NSMakeRect(NSMidX(r)-n.width/2,NSMidY(r)-n.height/2,n.width,n.height) display:YES];
 self.magnification=s;
}
-(void)scrollWheel:(NSEvent*)event{[self resizeTo:zoom(self.magnification,event.scrollingDeltaY*(event.hasPreciseScrollingDeltas?0.08:1))];}
-(void)mouseDown:(NSEvent*)e{if(e.clickCount==2)[self close];else [self performWindowDragWithEvent:e];}
-(void)copyPin:(id)s{copyObject(self.original);}
-(void)resetSize:(id)s{[self resizeTo:1];}
-(void)opacity:(id)s{self.alphaValue=self.alphaValue<1?1:0.55;}
-(void)dismiss:(id)s{[self close];}
-(void)savePin:(id)s{
 NSSavePanel *panel=NSSavePanel.savePanel;panel.level=NSFloatingWindowLevel+3;panel.nameFieldStringValue=@"PinLite.png";
 if([panel runModal]!=NSModalResponseOK)return;
 NSURL *url=panel.URL;
 if(![url.pathExtension.lowercaseString isEqual:@"png"]){alert(@"请使用 .png 扩展名");return;}
 NSData *png=[NSBitmapImageRep representationOfImageRepsInArray:@[[NSBitmapImageRep imageRepWithData:self.original.TIFFRepresentation]] usingType:NSBitmapImageFileTypePNG properties:@{}];
 if(!save_png(url.fileSystemRepresentation,png.bytes,png.length))alert(@"无法保存图片，请检查目录权限。");
}
-(void)recognize:(id)s{
 read_image((__bridge const void*)self.original,false);
}
-(void)translateImage:(id)s{read_image((__bridge const void*)self.original,true);}
-(void)rightMouseDown:(NSEvent*)event{
 NSMenu *m=[NSMenu new];
 entry(m,@"复制图片",self,@selector(copyPin:),@"c");
 entry(m,@"保存为 PNG…",self,@selector(savePin:),@"s");
 entry(m,@"识别文字与选字复制…",self,@selector(recognize:),@"t");
 entry(m,@"翻译图片文字…",self,@selector(translateImage:),@"");
 entry(m,@"原始大小",self,@selector(resetSize:),@"0");
 entry(m,@"切换半透明",self,@selector(opacity:),@"");
 entry(m,@"关闭贴图",self,@selector(dismiss:),@"w");
 [NSMenu popUpContextMenu:m withEvent:event forView:self.contentView];
}
-(BOOL)performKeyEquivalent:(NSEvent*)e{
 if(e.modifierFlags&NSEventModifierFlagCommand){
 NSString *k=e.charactersIgnoringModifiers;
 if([k isEqual:@"c"])[self copyPin:nil];else if([k isEqual:@"s"])[self savePin:nil];
 else if([k isEqual:@"w"])[self close];else if([k isEqual:@"t"])[self recognize:nil];
 else if([k isEqual:@"0"])[self resetSize:nil];else return [super performKeyEquivalent:e];return YES;}
 return [super performKeyEquivalent:e];
}
-(void)keyDown:(NSEvent*)e{if(e.keyCode==53)[self close];else [super keyDown:e];}
@end
@interface Surface:NSImageView
@end
@implementation Surface
-(BOOL)acceptsFirstMouse:(NSEvent*)event{return YES;}
-(void)mouseDown:(NSEvent*)event{[self.window mouseDown:event];}
-(void)rightMouseDown:(NSEvent*)event{[self.window rightMouseDown:event];}
-(void)scrollWheel:(NSEvent*)event{[self.window scrollWheel:event];}
@end
static Pin *pin(NSImage *image,BOOL show){
 if(!image.isValid || image.size.width<=0 || image.size.height<=0){if(show)alert(@"没有可用的图片");return nil;}
 NSRect r=NSScreen.mainScreen.visibleFrame;
 for(NSScreen *screen in NSScreen.screens)if(NSPointInRect(NSEvent.mouseLocation,screen.frame))r=screen.visibleFrame;
 double scale=MIN(1,MIN(r.size.width*0.8/image.size.width,r.size.height*0.8/image.size.height));
 double w=image.size.width*scale,h=image.size.height*scale;
 NSRect frame=NSMakeRect(NSMidX(r)-w/2,NSMidY(r)-h/2,w,h);
 Pin *p=[[Pin alloc]initWithContentRect:frame styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
 p.original=image;p.magnification=scale;p.releasedWhenClosed=NO;p.level=NSFloatingWindowLevel;p.hidesOnDeactivate=NO;p.hasShadow=YES;
 p.collectionBehavior=NSWindowCollectionBehaviorCanJoinAllSpaces|NSWindowCollectionBehaviorFullScreenAuxiliary;
 Surface *v=[[Surface alloc]initWithFrame:NSMakeRect(0,0,w,h)];v.image=image;v.imageScaling=NSImageScaleProportionallyUpOrDown;
 p.contentView=v;[pins addObject:p];
 if(show){[NSApp activateIgnoringOtherApps:YES];[p makeKeyAndOrderFront:nil];}
 return p;
}
void media_pin(const void*ptr){pin((__bridge NSImage*)ptr,YES);}
void deliver(const unsigned char *data,size_t len,int status){
 @autoreleasepool{
 NSData *bytes=[NSData dataWithBytes:data length:len];
 dispatch_async(dispatch_get_main_queue(),^{
 if(status==1)pin([[NSImage alloc]initWithData:bytes],YES);
 if(status<0)alert(@"截图失败，请检查系统设置中的屏幕录制权限。");});
 }
}
static void paste(void){pin([[NSImage alloc]initWithPasteboard:NSPasteboard.generalPasteboard],YES);}
static OSStatus hot(EventHandlerCallRef call,EventRef e,void *ctx){
 EventHotKeyID k={0};GetEventParameter(e,kEventParamDirectObject,typeEventHotKeyID,NULL,sizeof(k),NULL,&k);
 if(k.signature!='PnLt')return eventNotHandledErr;
 if(k.id>=3)media_action(k.id-3);else if(k.id==1)capture();else paste();return noErr;
}
@interface MenuActions:NSObject
@end
@implementation MenuActions
-(void)media:(NSMenuItem*)s{media_action((int)s.tag);}
-(void)shot:(id)s{capture();}
-(void)pasteImage:(id)s{paste();}
-(void)clearPins:(id)s{for(Pin *p in pins.allObjects)[p close];}
@end
int app_run(bool test){
 @autoreleasepool{
 [NSApplication sharedApplication];[NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];pins=[NSMutableSet set];
 if(test){
 NSImage *image=[NSImage imageWithSize:NSMakeSize(120,80) flipped:NO drawingHandler:^BOOL(NSRect r){[NSColor.blueColor setFill];NSRectFill(r);return YES;}];
 Pin *p=pin([[NSImage alloc]initWithData:image.TIFFRepresentation],NO);
 if(!p||pins.count!=1||p.level!=NSFloatingWindowLevel)return 2;
 [p resizeTo:2];if(p.frame.size.width!=240)return 3;[p opacity:nil];if(p.alphaValue>=1)return 4;
 [p close];if(pins.count)return 5;puts("synthetic image: decode, pin, zoom, opacity, close OK");return test_features();}
 static MenuActions *actions;actions=[MenuActions new];
 item=[NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
 item.button.image=[NSImage imageWithSystemSymbolName:@"pin.fill" accessibilityDescription:@"PinLite"];item.button.toolTip=@"PinLite";
 NSMenu *m=[NSMenu new];EventTypeSpec spec={kEventClassKeyboard,kEventHotKeyPressed};
 OSStatus result=InstallApplicationEventHandler(hot,1,&spec,NULL,NULL);
 EventHotKeyRef refs[2]={0};
 BOOL a=!result&&!RegisterEventHotKey(kVK_ANSI_P,controlKey|optionKey,(EventHotKeyID){'PnLt',1},GetApplicationEventTarget(),0,&refs[0]);
 BOOL b=!result&&!RegisterEventHotKey(kVK_ANSI_V,controlKey|optionKey,(EventHotKeyID){'PnLt',2},GetApplicationEventTarget(),0,&refs[1]);
 entry(m,a?@"截图并贴图    ⌃⌥P":@"截图并贴图（快捷键不可用）",actions,@selector(shot:),@"");
 entry(m,b?@"贴剪贴板图片    ⌃⌥V":@"贴剪贴板图片（快捷键不可用）",actions,@selector(pasteImage:),@"");
 [m addItem:NSMenuItem.separatorItem];
 NSArray *names=@[@"录制 GIF",@"录制视频 MP4",@"滚动长截图",@"停止并完成"];
 NSArray *keys=@[@"G",@"R",@"L",@"S"];
 UInt32 codes[]={kVK_ANSI_G,kVK_ANSI_R,kVK_ANSI_L,kVK_ANSI_S};
 static EventHotKeyRef mediaKeys[4];
 for(int i=0;i<4;i++){
  BOOL ok=!result&&!RegisterEventHotKey(codes[i],controlKey|optionKey,(EventHotKeyID){'PnLt',i+3},GetApplicationEventTarget(),0,&mediaKeys[i]);
  NSString *title=[names[i] stringByAppendingString:ok?[@"    ⌃⌥" stringByAppendingString:keys[i]]:@"（快捷键不可用）"];
  NSMenuItem *e=entry(m,title,actions,@selector(media:),@"");e.tag=i;
  if(i==3){stopItem=e;e.hidden=YES;}
  fprintf(stderr,"%s=%d ",[keys[i] UTF8String],ok);
 }
 [m addItem:NSMenuItem.separatorItem];entry(m,@"关闭所有贴图",actions,@selector(clearPins:),@"");
 quitItem=entry(m,@"退出 PinLite",NSApp,@selector(terminate:),@"q");item.menu=m;
 fprintf(stderr,"PinLite menu ready, hotkeys P=%d V=%d\n",a,b);
 [NSApp run];return 0;
 }
}
