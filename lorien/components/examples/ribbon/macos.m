// AppKit supplies events and time. Rust supplies edits, placement and ink.
#import <MetalKit/MetalKit.h>

typedef struct { double value, remembered; } Bend;
typedef enum { SetBend, Increase, Decrease, FineIncrease, FineDecrease, Minimum, Maximum, Straighten, Restore } Action;
extern const Bend *ribbon_initial(void);
extern const Bend *ribbon_action(double, double, uint32_t, double);
extern uint32_t ribbon_primary(double);
extern const char *ribbon_text(double, uint32_t);
extern const float *ribbon_draw(double, double, double);
extern size_t ribbon_count(void);
extern double ribbon_drag(double, double, double, double, double);

// Same instance layout, round ends and one-physical-pixel edge as strokes.js.
static NSString *const source =
@"#include <metal_stdlib>\n"
"using namespace metal;\n"
"struct Stroke { float4 ends, ink; };\n"
"struct Out { float4 pos [[position]]; float2 p; float2 size; float3 rgb; };\n"
"vertex Out vs(uint i [[vertex_id]], uint j [[instance_id]],\n"
"   constant float4& view [[buffer(0)]], device const Stroke* rows [[buffer(1)]]) {\n"
"  Stroke s = rows[j]; float2 d = s.ends.zw - s.ends.xy; float len = length(d);\n"
"  float2 u = len > 1e-6 ? d/len : float2(1,0);\n"
"  float2 margin(s.ink.x + view.z);\n"
"  float2 p = mix(-margin, float2(len,0)+margin, float2(i & 1, i >> 1));\n"
"  float2 xy = s.ends.xy + u*p.x + float2(-u.y,u.x)*p.y;\n"
"  return {float4(xy/view.xy*float2(2,-2)+float2(-1,1),0,1),p,float2(len,s.ink.x),s.ink.yzw};\n"
"}\n"
"fragment float4 fs(Out in [[stage_in]], constant float4& view [[buffer(0)]]) {\n"
"  float d = length(in.p-float2(clamp(in.p.x,0.f,in.size.x),0));\n"
"  float a = saturate(.5f + (in.size.y-d)/view.z); return float4(in.rgb*a,a);\n"
"}";

@interface Ribbon : MTKView
@property(strong) id<MTLCommandQueue> queue;
@property(strong) id<MTLRenderPipelineState> pipeline;
@property(nonatomic) double bend, start;
@property NSPoint press;
@property double from, goal, began, duration;
@property BOOL dragging;
@property Bend edit;
@property(strong) NSButton *toggle;
@end

@implementation Ribbon
- (instancetype)initWithFrame:(NSRect)frame device:(id<MTLDevice>)device {
    if (!(self = [super initWithFrame:frame device:device])) return nil;
    self.paused = YES;
    self.enableSetNeedsDisplay = YES;
    self.clearColor = MTLClearColorMake(10./255,18./255,31./255,1);
    _edit = *ribbon_initial();
    _bend = _edit.value;
    _toggle = [NSButton buttonWithTitle:@"" target:self action:@selector(toggleBend:)];
    _toggle.bordered = NO;
    _toggle.font = [NSFont systemFontOfSize:15];
    _toggle.contentTintColor = [NSColor colorWithSRGBRed:.46 green:.92 blue:.81 alpha:1];
    [self describeEdit];
    _queue = [device newCommandQueue];
    NSError *error = nil;
    id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:&error];
    if (!library) { NSLog(@"%@",error); return nil; }
    MTLRenderPipelineDescriptor *pipeline = [MTLRenderPipelineDescriptor new];
    pipeline.vertexFunction = [library newFunctionWithName:@"vs"];
    pipeline.fragmentFunction = [library newFunctionWithName:@"fs"];
    MTLRenderPipelineColorAttachmentDescriptor *color = pipeline.colorAttachments[0];
    color.pixelFormat = self.colorPixelFormat;
    color.blendingEnabled = YES;
    color.sourceRGBBlendFactor = color.sourceAlphaBlendFactor = MTLBlendFactorOne;
    color.destinationRGBBlendFactor = color.destinationAlphaBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
    _pipeline = [device newRenderPipelineStateWithDescriptor:pipeline error:&error];
    if (!_pipeline || !_queue) { NSLog(@"%@",error); return nil; }
    return self;
}
- (id<MTLCommandBuffer>)encode:(MTLRenderPassDescriptor *)pass {
    NSSize s = self.bounds.size;
    const float *rows = ribbon_draw(s.width,s.height,_bend);
    if (!rows) return nil;
    size_t count = ribbon_count();
    // An immutable copy per submitted frame keeps the next drag from
    // overwriting an in-flight command. MTKView bounds drawable count.
    id<MTLBuffer> ink = [self.device newBufferWithBytes:rows length:count*32 options:MTLResourceStorageModeShared];
    if (!ink) return nil;
    float view[] = {s.width,s.height,s.width/pass.colorAttachments[0].texture.width,0};
    id<MTLCommandBuffer> command = [_queue commandBuffer];
    id<MTLRenderCommandEncoder> enc = [command renderCommandEncoderWithDescriptor:pass];
    if (!enc) return nil;
    [enc setRenderPipelineState:_pipeline];
    [enc setVertexBytes:view length:sizeof view atIndex:0];
    [enc setFragmentBytes:view length:sizeof view atIndex:0];
    [enc setVertexBuffer:ink offset:0 atIndex:1];
    [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:count];
    [enc endEncoding];
    return command;
}
// The view runs only during a key or cancellation transition.
- (void)stopMotion {
    self.paused = YES;
    self.enableSetNeedsDisplay = YES;
    _duration = 0;
}
- (void)describeEdit {
    _toggle.tag = ribbon_primary(_edit.value);
    _toggle.title = @(ribbon_text(_edit.value,1));
    [_toggle setAccessibilityHelp:@(ribbon_text(_edit.value,3))];
}
- (BOOL)apply:(Action)action input:(double)value {
    if (_dragging) return NO;
    const Bend *next = ribbon_action(_edit.value,_edit.remembered,action,value);
    if (!next) return NO;
    _edit = *next;
    [self describeEdit];
    if (action == SetBend) self.bend = _edit.value;
    else [self travel:_edit.value];
    return YES;
}
- (void)toggleBend:(id)sender {
    [self apply:(Action)_toggle.tag input:0];
}
- (void)travel:(double)target {
    _from = _bend;
    _goal = fmax(-1,fmin(1,target));
    _began = CACurrentMediaTime();
    _duration = .36 * sqrt(fabs(_goal - _from) / 2.);
    if (!_duration || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
        [self stopMotion];
        self.bend = _goal;
        return;
    }
    self.enableSetNeedsDisplay = NO;
    self.paused = NO;
}
- (void)advance:(double)time {
    if (!_duration) return;
    double t = fmin(1,fmax(0,(time-_began)/_duration));
    _bend = _from + (_goal-_from)*t*t*(3-2*t);
    if (t >= 1) {
        _bend = _goal;
        [self stopMotion];
    }
}
- (void)drawRect:(NSRect)dirty {
    [self advance:CACurrentMediaTime()];
    MTLRenderPassDescriptor *pass = self.currentRenderPassDescriptor;
    if (!pass) return;
    id<MTLCommandBuffer> command = [self encode:pass];
    [command presentDrawable:self.currentDrawable];
    [command commit];
}
- (BOOL)acceptsFirstResponder { return YES; }
- (void)setBend:(double)value {
    _bend = fmax(-1,fmin(1,value));
    self.needsDisplay = YES;
}
- (void)mouseDown:(NSEvent *)event {
    [self.window makeFirstResponder:self];
    [self stopMotion];
    _press = event.locationInWindow;
    _start = _bend;
    _dragging = YES;
}
- (void)mouseDragged:(NSEvent *)event {
    if (!_dragging) return;
    NSSize s = self.bounds.size;
    NSPoint p = event.locationInWindow;
    self.bend = ribbon_drag(s.width,s.height,_start,p.x-_press.x,_press.y-p.y);
}
- (void)mouseUp:(NSEvent *)event {
    if (!_dragging) return;
    [self mouseDragged:event];
    _dragging = NO;
    if (_bend == _start || ![self apply:SetBend input:_bend]) [self travel:_edit.value];
}
- (void)cancelOperation:(id)sender {
    if (_dragging) [self travel:_edit.value];
    _dragging = NO;
}
- (void)keyDown:(NSEvent *)event {
    if (event.keyCode == 53) { [self cancelOperation:nil]; return; }
    if (_dragging) return;
    if (event.modifierFlags & (NSEventModifierFlagControl|NSEventModifierFlagOption|NSEventModifierFlagCommand)) {
        [super keyDown:event];
        return;
    }
    BOOL fine = (event.modifierFlags & NSEventModifierFlagShift) != 0;
    switch(event.keyCode) {
        case 123: case 125: [self apply:fine ? FineDecrease : Decrease input:0]; break;
        case 124: case 126: [self apply:fine ? FineIncrease : Increase input:0]; break;
        case 115: [self apply:Minimum input:0]; break;
        case 119: [self apply:Maximum input:0]; break;
        default:
            if ([event.charactersIgnoringModifiers isEqual:@"0"]) [self apply:Straighten input:0];
            else if ([event.charactersIgnoringModifiers.lowercaseString isEqual:@"r"]) [self apply:Restore input:0];
            else [super keyDown:event];
    }
}
- (BOOL)isAccessibilityElement { return YES; }
- (NSString *)accessibilityRole { return NSAccessibilitySliderRole; }
- (NSString *)accessibilityLabel { return @(ribbon_text(_edit.value,0)); }
- (NSString *)accessibilityHelp { return @(ribbon_text(_edit.value,2)); }
- (id)accessibilityValue { return @(round(_bend * 100)); }
- (id)accessibilityMinValue { return @(-100); }
- (id)accessibilityMaxValue { return @(100); }
- (BOOL)accessibilityPerformIncrement { return [self apply:Increase input:0]; }
- (BOOL)accessibilityPerformDecrement { return [self apply:Decrease input:0]; }
@end

@interface Session : NSObject <NSApplicationDelegate, NSWindowDelegate>
@property(strong) NSWindow *window;
@property(strong) Ribbon *canvas;
@end
@implementation Session
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender { return YES; }
- (void)windowWillClose:(NSNotification *)note { [_canvas stopMotion]; }
- (void)windowDidResignKey:(NSNotification *)note { [_canvas cancelOperation:nil]; }
- (void)windowWillStartLiveResize:(NSNotification *)note { [_canvas cancelOperation:nil]; }
@end

static int check(Ribbon *canvas);
int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc == 2 && !strcmp(argv[1],"--samples")) {
            double w,h,v;
            while (scanf("%lf%lf%lf",&w,&h,&v) == 3) {
                const float *rows = ribbon_draw(w,h,v);
                uint32_t count = (uint32_t)ribbon_count();
                if (!fwrite(&count,4,1,stdout) ||
                    (count && fwrite(rows,32,count,stdout)!=count)) return 1;
            }
            return feof(stdin) ? 0 : 1;
        }
        [NSApplication sharedApplication];
        id<MTLDevice> gpu = MTLCreateSystemDefaultDevice();
        if (!gpu) { fprintf(stderr,"No Metal device\n"); return 2; }
        NSRect rect = NSMakeRect(0,0,1000,600);
        Ribbon *canvas = [[Ribbon alloc] initWithFrame:rect device:gpu];
        if (!canvas) return 1;
        if (argc == 2 && !strcmp(argv[1],"--check")) return check(canvas);
        Session *session = [Session new];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        NSApp.delegate = session;
        session.window = [[NSWindow alloc] initWithContentRect:rect styleMask:
            NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable|NSWindowStyleMaskMiniaturizable
            backing:NSBackingStoreBuffered defer:NO];
        NSWindow *window = session.window;
        window.releasedWhenClosed = NO;
        window.delegate = session;
        window.minSize = NSMakeSize(280,260);
        window.title = @"Ribbon";
        window.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
        window.backgroundColor = [NSColor colorWithSRGBRed:10./255 green:18./255 blue:31./255 alpha:1];
        session.canvas = canvas;
        NSView *root = window.contentView;
        canvas.frame = NSMakeRect(0,56,rect.size.width,rect.size.height-56);
        canvas.autoresizingMask = NSViewWidthSizable|NSViewHeightSizable;
        [root addSubview:canvas];
        NSTextField *guide = [NSTextField labelWithString:@"Drag the centre"];
        guide.frame = NSMakeRect(18,24,126,22);
        guide.textColor = [NSColor secondaryLabelColor];
        guide.font = [NSFont systemFontOfSize:14];
        [root addSubview:guide];
        canvas.toggle.frame = NSMakeRect(rect.size.width-128,12,118,44);
        canvas.toggle.autoresizingMask = NSViewMinXMargin;
        [root addSubview:canvas.toggle];
        canvas.nextKeyView = canvas.toggle;
        canvas.toggle.nextKeyView = canvas;
        [window makeFirstResponder:canvas];
        [window center];
        [window makeKeyAndOrderFront:nil];
        [NSApp activate];
        [NSApp run];
        (void)session.window;
    }
    return 0;
}
#include "check.inc"
