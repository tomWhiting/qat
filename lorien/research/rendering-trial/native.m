// One view per process. Borrow the scene on the main thread and copy each
// active prefix before submitting. MTKView limits outstanding drawables.
#import <MetalKit/MetalKit.h>
#include "target/stroke.inc"

#ifdef LINES
#define SUBJECT @"Harbour to Museum"
#define RECORD_SIZE 19552
#define LABEL_COUNT 16
extern const char *trial_description(void);
extern double trial_goal(int);
typedef struct {float xyz[3],rgb[3]; char text[32];} Label;
#else
#define SUBJECT @"Playback"
#define RECORD_SIZE 18612
#define LABEL_COUNT 0
static double trial_goal(int state){return state>0?1.:0.;}
#endif
typedef struct {
    uint32_t count, vertices;
    float caption[3], xy[7][2];
    char label[64];
    float contour[261][2], ink[512][8];
#ifdef LINES
    Label labels[16];
    int selected;double layout[5];
#endif
} Frame;
_Static_assert(sizeof(Frame)==RECORD_SIZE && offsetof(Frame,ink)==2228, "scene ABI");
#ifdef LINES
extern const Frame *trial_view(double,double,double,int,double,double);
#endif
extern const Frame *trial_draw(double,double,double,int,uint32_t);
extern int trial_action(int,int), trial_pick(double,double);
extern double trial_step(int,double,double);
extern const char *trial_help(void);

// The same convex fan and coverage atlas as web/gpu.mjs.
static NSString *const extra =
@"struct Solid { float4 pos [[position]]; };\n"
"vertex Solid ground(uint n [[vertex_id]],constant float4& view [[buffer(0)]],device const float2* rim [[buffer(1)]]) {\n"
" float2 pt=n%3==0 ? view.xy*.5 : rim[n/3+n%3-1];\n"
" return {float4(pt/view.xy*float2(2,-2)+float2(-1,1),0,1)}; }\n"
"fragment float4 fill(){return float4(19,32,46,255)/255.f;}\n"
"struct Letter {float4 pos [[position]]; float2 uv;};\n"
"vertex Letter glyph(uint i [[vertex_id]],uint j [[instance_id]],constant float4& view [[buffer(0)]],device const float4* run [[buffer(1)]]) {\n"
" float4 g=run[j];float2 corner(i&1,i>>1);float2 xy=g.xy+corner*g.z;\n"
" float2 tile(fmod(g.w,32.f),floor(g.w/32.f));\n"
" return {float4(xy/view.xy*float2(2,-2)+float2(-1,1),0,1),(tile+corner)/32.f};}\n"
"fragment float4 word(Letter in [[stage_in]], texture2d<float> atlas [[texture(0)]],constant float4 &colour [[buffer(1)]]) {\n"
" constexpr sampler s(filter::linear);float2 u=dfdx(in.uv)*.25,v=dfdy(in.uv)*.25;\n"
" float a=saturate(.295f*(atlas.sample(s,in.uv-u-v).r+atlas.sample(s,in.uv+u-v).r+atlas.sample(s,in.uv-u+v).r+atlas.sample(s,in.uv+u+v).r));\n"
" return float4(colour.rgb*a,a);}";

static id<MTLRenderPipelineState> pipeline(id<MTLDevice> device,id<MTLLibrary> lib,NSString *v,NSString *f) {
    MTLRenderPipelineDescriptor *d=[MTLRenderPipelineDescriptor new];
    d.vertexFunction=[lib newFunctionWithName:v];
    d.fragmentFunction=[lib newFunctionWithName:f];
    MTLRenderPipelineColorAttachmentDescriptor *color=d.colorAttachments[0];
    color.pixelFormat=MTLPixelFormatBGRA8Unorm;
    color.blendingEnabled=YES;
    color.sourceRGBBlendFactor=color.sourceAlphaBlendFactor=MTLBlendFactorOne;
    color.destinationRGBBlendFactor=color.destinationAlphaBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
    NSError *error=nil;
    id<MTLRenderPipelineState> p=[device newRenderPipelineStateWithDescriptor:d error:&error];
    if(!p) NSLog(@"%@",error);
    return p;
}

@interface Playback:MTKView {
    id<MTLCommandQueue> queue;
    id<MTLRenderPipelineState> fill, ink, letters;
    id<MTLTexture> atlas;
    float advances[1024];
    double last;
#ifdef LINES
    NSPoint pan, origin, down;
    BOOL holding, moved;
    int press;
#endif
}
@property int state;
@property double phase;
@property unsigned submissions;
@property unsigned glyphs;
@property const Frame *scene;
@end

@implementation Playback
- (instancetype)initWithFrame:(NSRect)rect device:(id<MTLDevice>)device {
    if(!(self=[super initWithFrame:rect device:device]))return nil;
    self.enableSetNeedsDisplay=YES;
    self.paused=YES;
    self.clearColor=MTLClearColorMake(.043,.071,.11,1);
    queue=[device newCommandQueue];
    NSError *error=nil;
    id<MTLLibrary> lib=[device newLibraryWithSource:[source stringByAppendingString:extra] options:nil error:&error];
    if(!lib){NSLog(@"%@",error);return nil;}
    fill=pipeline(device,lib,@"ground",@"fill");
    ink=pipeline(device,lib,@"vs",@"fs");
    letters=pipeline(device,lib,@"glyph",@"word");
    if(!queue||!ink||!fill||!letters)return nil;
    NSString *path=[NSProcessInfo.processInfo.arguments.firstObject.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"font.bin"];
    NSData *bytes=[NSData dataWithContentsOfFile:path];
    if(bytes.length!=4198400){NSLog(@"Missing coverage atlas at %@",path);return nil;}
    memcpy(advances,bytes.bytes,4096);
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm width:2048 height:2048 mipmapped:NO];
    desc.storageMode=MTLStorageModeShared;
    atlas=[device newTextureWithDescriptor:desc];
    if(!atlas)return nil;
    [atlas replaceRegion:MTLRegionMake2D(0,0,2048,2048) mipmapLevel:0 withBytes:(const uint8_t*)bytes.bytes+4096 bytesPerRow:2048];
    _state=-4;
    return self;
}
- (id<MTLCommandBuffer>)encode:(MTLRenderPassDescriptor*)pass {
    NSSize size=self.bounds.size;
#ifdef LINES
    const Frame *f=trial_view(size.width,size.height,_phase,_state,pan.x,pan.y);
#else
    const Frame *f=trial_draw(size.width,size.height,_phase,_state,512);
#endif
    if(!f)return nil;
    float view[]={size.width,size.height,size.width/pass.colorAttachments[0].texture.width,0};
    unsigned n=0;
    id<MTLBuffer> strokes=[self.device newBufferWithBytes:f->ink length:32*f->count options:MTLResourceStorageModeShared];
    if(!strokes)return nil;
    id<MTLCommandBuffer> cmd=[queue commandBuffer];
    id<MTLRenderCommandEncoder> e=[cmd renderCommandEncoderWithDescriptor:pass];
    if(!e)return nil;
    [e setVertexBytes:view length:sizeof view atIndex:0];
    [e setFragmentBytes:view length:sizeof view atIndex:0];
    [e setRenderPipelineState:fill];
    [e setVertexBytes:f->contour length:f->vertices*8 atIndex:1];
    [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:(f->vertices-1)*3];
    [e setRenderPipelineState:ink];
    [e setVertexBuffer:strokes offset:0 atIndex:1];
    [e drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:f->count];
    [e setRenderPipelineState:letters];
    [e setFragmentTexture:atlas atIndex:0];
    for(int i=-1;i<LABEL_COUNT;++i){
        const float *xyz=f->caption;
        const unsigned char *text=(const unsigned char*)f->label;
        float colour[4]={225./255,237./255,251./255,1};
#ifdef LINES
        if(i>=0){
            const Label *label=&f->labels[i];
            xyz=label->xyz;text=(const unsigned char*)label->text;
            memcpy(colour,label->rgb,3*sizeof(float));
        }
#endif
        if(xyz[2]<=0)continue;
        float run[64][4], scale=xyz[2],pen=xyz[0];
        unsigned count=0;
        for(const unsigned char *s=text;*s;s++){
            if(!advances[*s]){[e endEncoding];return nil;}
            pen-=advances[*s]*scale/80;
        }
        for(const unsigned char *s=text;*s;s++){
            if(*s!=' '){
                run[count][0]=pen-.2*scale;run[count][1]=xyz[1]-.8*scale;
                run[count][2]=1.6*scale;run[count][3]=*s;count++;
            }
            pen+=advances[*s]*scale/40;
        }
        if(!count)continue;
        [e setVertexBytes:run length:16*count atIndex:1];
        [e setFragmentBytes:colour length:sizeof colour atIndex:1];
        [e drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:count];
        n+=count;
    }
    [e endEncoding];
    _glyphs=n;_scene=f;
    return cmd;
}
- (BOOL)apply:(int)op {
    int next=trial_action(_state,op);
    if(next==_state)return NO;
    if(trial_goal(next)!=trial_goal(_state))last=CACurrentMediaTime();
    _state=next;
    self.needsDisplay=YES;
    return YES;
}
- (void)advance:(double)seconds {
#ifdef LINES
    if(holding)return;
#endif
    _phase=trial_step(_state,_phase,seconds);
    BOOL done=_phase==trial_goal(_state);
    if(self.paused!=done){self.paused=done;self.enableSetNeedsDisplay=done;}

}
- (void)submit:(id<MTLCommandBuffer>)cmd {
    [cmd commit];_submissions++;
}
- (void)drawRect:(NSRect)dirty {
    double now=CACurrentMediaTime();
    [self advance:NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion?1:now-last];
    last=now;
    MTLRenderPassDescriptor *pass=self.currentRenderPassDescriptor;
    if(!pass)return;
    id<MTLCommandBuffer> cmd=[self encode:pass];
    if(!cmd){NSLog(@"View unavailable");return;}
    [cmd presentDrawable:self.currentDrawable];[self submit:cmd];
}
- (BOOL)acceptsFirstResponder{return YES;}
#ifdef LINES
- (NSPoint)position:(NSEvent*)event {
    NSPoint p=[self convertPoint:event.locationInWindow fromView:nil];
    return NSMakePoint(p.x,self.bounds.size.height-p.y);
}
- (void)grab:(NSPoint)p {
    holding=YES;
    moved=NO;
    origin=pan;
    down=p;
    press=trial_pick(p.x,p.y);
    self.paused=YES;
    self.enableSetNeedsDisplay=YES;
}
- (void)pull:(NSPoint)p {
    if(!holding)return;
    double x=p.x-down.x,y=p.y-down.y;
    if(!moved&&hypot(x,y)<3)return;
    moved=YES;
    pan=NSMakePoint(origin.x+x,origin.y+y);
    self.needsDisplay=YES;
}
- (void)releaseGrab:(BOOL)cancel {
    if(!holding)return;
    holding=NO;
    if(cancel)pan=origin;
    else if(!moved)[self apply:press];
    last=CACurrentMediaTime();
    self.needsDisplay=YES;
}
- (void)mouseDown:(NSEvent*)event {
    [self.window makeFirstResponder:self];
    [self grab:[self position:event]];
}
- (void)mouseDragged:(NSEvent*)event { [self pull:[self position:event]]; }
- (void)mouseUp:(NSEvent*)event {
    [self pull:[self position:event]];
    [self releaseGrab:NO];
}
- (BOOL)resignFirstResponder {
    [self releaseGrab:YES];
    return [super resignFirstResponder];
}
#else
- (void)mouseDown:(NSEvent*)event{
    [self.window makeFirstResponder:self];
    NSPoint p=[self convertPoint:event.locationInWindow fromView:nil];
    [self apply:trial_pick(p.x,self.bounds.size.height-p.y)];
}
#endif
- (void)keyDown:(NSEvent*)event{
#ifdef LINES
    if(holding){
        if(event.keyCode==53)[self releaseGrab:YES];
        return;
    }
    if(event.keyCode==115){pan=NSZeroPoint;self.needsDisplay=YES;return;}
#endif
    switch(event.keyCode){
        case 123: case 125:[self apply:-4];break;
        case 124: case 126:[self apply:-3];break;
        case 36: case 49:if(!event.isARepeat)[self apply:-1];break;
        case 53:[self apply:-2];break;
        default:[super keyDown:event];
    }
}
- (BOOL)isAccessibilityElement{return YES;}
- (NSString*)accessibilityRole{return NSAccessibilitySliderRole;}
- (NSString*)accessibilityLabel{return SUBJECT;}
- (NSString*)accessibilityHelp{return @(trial_help());}
- (id)accessibilityValue{return @(abs(_state));}
- (NSString*)accessibilityValueDescription{
#ifdef LINES
    return @(trial_description());
#else
    return _scene?@(_scene->label):@"";
#endif
}
#ifdef LINES
- (void)scrollWheel:(NSEvent*)event {
    if(holding)return;
    if(event.scrollingDeltaY<0 && self.state>0)[self apply:-2];
    else if(event.scrollingDeltaY>0 && self.state<0){
        NSPoint p=[self convertPoint:event.locationInWindow fromView:nil];
        [self apply:trial_pick(p.x,self.bounds.size.height-p.y)];
    }
}
#endif
- (id)accessibilityMinValue{return @1;}
- (id)accessibilityMaxValue{return @7;}
- (BOOL)accessibilityPerformIncrement{return [self apply:-3];}
- (BOOL)accessibilityPerformDecrement{return [self apply:-4];}
- (BOOL)accessibilityPerformPress{return [self apply:-1];}
@end

#include "verify.inc"
int main(int argc,const char **argv) {
    @autoreleasepool {
        if(argc==2&&!strcmp(argv[1],"--samples"))return samples();
        id<MTLDevice> device=MTLCreateSystemDefaultDevice();
        if(!device){fprintf(stderr,"Metal unavailable\n");return 2;}
        [NSApplication sharedApplication];
        if(argc==2&&!strcmp(argv[1],"--check"))return check(device);
        NSRect rect=NSMakeRect(0,0,1000,610);
        Playback *view=[[Playback alloc]initWithFrame:rect device:device];
        if(!view)return 1;
        NSWindow *window=[[NSWindow alloc]initWithContentRect:rect styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
        window.releasedWhenClosed=NO;
        window.contentMinSize=NSMakeSize(280,280);
        window.contentMaxSize=NSMakeSize(4096,4096);
        window.title=[@"Lorien · " stringByAppendingString:SUBJECT];
        window.contentView=view;
        [window makeFirstResponder:view];
        [window center];
        [NSNotificationCenter.defaultCenter addObserverForName:NSWindowWillCloseNotification object:window queue:nil usingBlock:^(NSNotification *n){(void)n;[NSApp stop:nil];}];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        [window makeKeyAndOrderFront:nil];
        [NSApp activate];[NSApp run];
    }
    return 0;
}
