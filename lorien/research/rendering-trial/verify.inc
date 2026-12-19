// No display is required for the ABI comparison.
static int samples(void){
    double w,h,t;
    int state;
    unsigned budget;
    while(scanf("%lf%lf%lf%d%u",&w,&h,&t,&state,&budget)==5){
        const Frame *f=trial_draw(w,h,t,state,budget);
        uint32_t size=f?sizeof(Frame):0;
        if(!fwrite(&size,4,1,stdout))return 1;
        if(!f)continue;
        if(!fwrite(f,size,1,stdout))return 1;
        for(int i=0;i<7;i++){
            int pick=trial_pick(f->xy[i][0],f->xy[i][1]);
            int actions[]={pick,trial_action(state,pick),trial_action(state,-i-1)};
            if(!fwrite(actions,sizeof actions,1,stdout))return 1;
        }
    }
    return feof(stdin)?0:1;
}

#define CHECK(x) do { if(!(x)){fprintf(stderr,"Failed at %d: %s\n",__LINE__,#x);return 1;} } while(0)
static int verify(Playback *view,MTLRenderPassDescriptor *pass){
    id<MTLCommandBuffer> cmd=[view encode:pass];
    CHECK(cmd);
    [view submit:cmd];
    [cmd waitUntilCompleted];
    CHECK(cmd.status==MTLCommandBufferStatusCompleted);
    const Frame *f=view.scene;
    #ifdef LINES
    CHECK(f->count>16&&f->count<=512&&view.glyphs>30);
#else
    CHECK(f->count==16&&view.glyphs>12);
#endif
    id<MTLTexture> texture=pass.colorAttachments[0].texture;
    unsigned index=abs(view.state)-1;
    for(unsigned i=0;i<7;i++){
        uint8_t p[4]={0};
        [texture getBytes:p bytesPerRow:4 fromRegion:MTLRegionMake2D((int)f->xy[i][0],(int)f->xy[i][1],1,1) mipmapLevel:0];
        if(i==index)CHECK(p[2]>175&&p[0]<140);
        else CHECK(p[1]>180&&p[0]>155&&p[2]<160);
    }
    uint8_t region[4];
    [texture getBytes:region bytesPerRow:4 fromRegion:MTLRegionMake2D(texture.width/2+20,texture.height/2-36,1,1) mipmapLevel:0];
    CHECK(region[0]==46&&region[1]==32&&region[2]==19);
    // In the caption band only the glyph shader can produce white.
    uint8_t row[1280*4];
    size_t light=0;
    for(int y=(int)f->caption[1]-13;y<=(int)f->caption[1]+13;y++){
        [texture getBytes:row bytesPerRow:4*texture.width fromRegion:MTLRegionMake2D(0,y,texture.width,1) mipmapLevel:0];
        for(size_t x=0;x<texture.width;x++)if(row[x*4+2]>145)light++;
    }
    CHECK(light>100);
    return 0;
}

static int check(id<MTLDevice> device){
    for(int i=0;i<2;i++)@autoreleasepool{
        int w=i?1280:390,h=i?720:640;
        Playback *v=[[Playback alloc]initWithFrame:NSMakeRect(0,0,w,h) device:device];
        CHECK(v);
        MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:v.colorPixelFormat width:w height:h mipmapped:NO];
        d.storageMode=MTLStorageModeShared;d.usage=MTLTextureUsageRenderTarget;
        MTLRenderPassDescriptor *p=[MTLRenderPassDescriptor renderPassDescriptor];
        p.colorAttachments[0].texture=[device newTextureWithDescriptor:d];
        p.colorAttachments[0].loadAction=MTLLoadActionClear;
        p.colorAttachments[0].storeAction=MTLStoreActionStore;
        p.colorAttachments[0].clearColor=v.clearColor;
        CHECK(p.colorAttachments[0].texture);
        CHECK(!verify(v,p));
#ifdef LINES
        NSPoint park=NSMakePoint(w/2,h/2-fmin(h*.135,91));
        [v grab:park];
        [v pull:NSMakePoint(park.x+37,park.y+31)];
        CHECK(!verify(v,p));
        CHECK(fabs(v.scene->xy[1][0]-park.x-37)<.001&&fabs(v.scene->xy[1][1]-park.y-31)<.001);
        CHECK(trial_pick(park.x+37,park.y+31)==2);
        [v releaseGrab:YES];
        CHECK(v.state==-4&&!verify(v,p));
        CHECK(fabs(v.scene->xy[1][0]-park.x)<.001);
        [v grab:park];
        [v releaseGrab:NO];
        [v advance:.4];CHECK(v.state==2&&!verify(v,p));
        CHECK([v.accessibilityValueDescription containsString:@"Park"]);
        CHECK([v apply:-2]);[v advance:.2];
        CHECK(v.phase==.5&&!verify(v,p));
        Frame before=*v.scene;
        CHECK([v accessibilityPerformPress]);
        CHECK(!verify(v,p)&&!memcmp(v.scene,&before,sizeof before));
        [v advance:.2];CHECK(!verify(v,p));
        CHECK([v accessibilityPerformIncrement]);CHECK(v.state==3&&!verify(v,p));
        CHECK([v apply:-2]);[v advance:.4];CHECK(v.state==-2&&!verify(v,p));
        CHECK([v apply:trial_pick(w/2,h/2+fmin(h*.135,91))]);
        [v advance:.4];CHECK(v.phase==-1&&!verify(v,p));
        CHECK([v.accessibilityValueDescription containsString:@"Local"]);
        CHECK(!trial_draw(w,h,0,6,15)&&trial_pick(v.scene->xy[6][0],v.scene->xy[6][1])==7);
#else
        CHECK([v accessibilityPerformPress]);
        [v advance:.4];CHECK(!verify(v,p));
        CHECK([v apply:trial_pick(v.scene->xy[1][0],v.scene->xy[1][1])]);
        CHECK(v.state==2&&!verify(v,p));
        CHECK([v.accessibilityValueDescription containsString:@"6.8 ms"]);
        CHECK([v apply:-2]);[v advance:.2];
        CHECK(!v.paused&&v.phase==.5&&!verify(v,p));
        Frame before=*v.scene;
        CHECK([v accessibilityPerformPress]);
        CHECK(!verify(v,p)&&!memcmp(v.scene,&before,sizeof before));
        [v advance:.2];CHECK(!verify(v,p));
        CHECK(!trial_draw(w,h,0,6,15)&&trial_pick(v.scene->xy[1][0],v.scene->xy[1][1])==2);
        CHECK([v accessibilityPerformIncrement]);CHECK(!verify(v,p));
        CHECK(v.state==3&&[v.accessibilityValueDescription containsString:@"6.4 ms"]);
#endif
        unsigned at=v.submissions;
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:.15]];
        CHECK(v.paused&&v.submissions==at);
        printf("%s %dx%d %u offscreen submissions, idle %u, %u strokes, %u vertices, %u glyphs, %lu byte target\n",device.name.UTF8String,w,h,at,v.submissions-at,v.scene->count,v.scene->vertices,v.glyphs,(unsigned long)p.colorAttachments[0].texture.allocatedSize);
    }
    return 0;
}
