// Offscreen Metal readback. No activation, existing windows or input devices.
static NSEvent *mouse(NSEventType type, CGFloat y) {
    return [NSEvent mouseEventWithType:type location:NSMakePoint(500,y) modifierFlags:0
        timestamp:0 windowNumber:0 context:nil eventNumber:0 clickCount:1 pressure:1];
}
static int check(Ribbon *canvas) {
    [canvas mouseDown:mouse(NSEventTypeLeftMouseDown,420)];
    [canvas mouseDragged:mouse(NSEventTypeLeftMouseDragged,320)];
    if (fabs(canvas.bend-(.72-100./(880*.19))) > 1e-10) return 1;
    [canvas cancelOperation:nil];
    [canvas mouseUp:mouse(NSEventTypeLeftMouseUp,300)];
    [canvas advance:CACurrentMediaTime()+1];
    if (canvas.bend != .72 || !canvas.paused) return 1;
    if (![canvas.accessibilityLabel isEqual:@"Bend the line"] ||
        ![canvas.accessibilityHelp containsString:@"Escape"] ||
        ![canvas.toggle.title isEqual:@"Straighten"]) return 1;
    if (![canvas accessibilityPerformDecrement]) return 1;
    [canvas advance:CACurrentMediaTime()+1];
    double edited = canvas.bend;
    if (fabs(edited-.67)>1e-12) return 1;
    [canvas.toggle performClick:nil];
    if (![canvas.toggle.title isEqual:@"Restore bend"]) return 1;
    if (canvas.duration > 0) {
        [canvas advance:canvas.began+canvas.duration*.5];
        if (fabs(canvas.bend-edited*.5)>1e-6) return 1;
    }
    double midway = canvas.bend;
    [canvas.toggle performClick:nil];
    if (canvas.duration > 0 && canvas.bend != midway) return 1;
    [canvas advance:CACurrentMediaTime()+1];
    if (canvas.bend != edited || !canvas.paused) return 1;
    [canvas keyDown:[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
        modifierFlags:0 timestamp:0 windowNumber:0 context:nil characters:@"0"
        charactersIgnoringModifiers:@"0" isARepeat:NO keyCode:29]];
    [canvas advance:CACurrentMediaTime()+1];
    if (canvas.bend != 0 || !canvas.paused) return 1;
    [canvas mouseDown:mouse(NSEventTypeLeftMouseDown,300)];
    [canvas mouseDragged:mouse(NSEventTypeLeftMouseDragged,230)];
    if ([canvas accessibilityPerformIncrement]) return 1;
    [canvas cancelOperation:nil];
    [canvas advance:CACurrentMediaTime()+1];
    [canvas keyDown:[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
        modifierFlags:0 timestamp:0 windowNumber:0 context:nil characters:@"r"
        charactersIgnoringModifiers:@"r" isARepeat:NO keyCode:15]];
    [canvas advance:CACurrentMediaTime()+1];
    if (canvas.bend != edited) return 1;
    [canvas mouseDown:mouse(NSEventTypeLeftMouseDown,420)];
    [canvas mouseUp:mouse(NSEventTypeLeftMouseUp,260)];
    double negative = canvas.bend;
    if (negative >= 0 || [canvas apply:Restore input:0]) return 1;
    [canvas.toggle performClick:nil];
    [canvas advance:CACurrentMediaTime()+1];
    if (canvas.bend != 0 || ![canvas accessibilityPerformIncrement]) return 1;
    [canvas advance:CACurrentMediaTime()+1];
    if (canvas.bend != .05 || !canvas.paused) return 1;
    MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:canvas.colorPixelFormat width:1000 height:600 mipmapped:NO];
    d.storageMode = MTLStorageModeShared;
    d.usage = MTLTextureUsageRenderTarget;
    id<MTLTexture> tex = [canvas.device newTextureWithDescriptor:d];
    if (!tex) return 1;
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = tex;
    pass.colorAttachments[0].clearColor = canvas.clearColor;
    pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    for (NSNumber *bend in @[@0.72,@0,@(-0.72)]) {
        canvas.bend = bend.doubleValue;
        id<MTLCommandBuffer> cmd = [canvas encode:pass];
        if (!cmd) return 1;
        [cmd commit];
        [cmd waitUntilCompleted];
        if (cmd.status != MTLCommandBufferStatusCompleted) return 1;
        uint8_t pixel[4] = {0};
        size_t y = (size_t)round(300. - 880.*.19*canvas.bend);
        [tex getBytes:pixel bytesPerRow:4 fromRegion:MTLRegionMake2D(500,y,1,1) mipmapLevel:0];
        if (pixel[1]<220 || pixel[2]>120 || pixel[0]<175) return 1;
    }
    printf("%s: drag, cancel, reverse, 0/R, accessibility steps, rest and three Metal grip positions verified\n",canvas.device.name.UTF8String);
    return 0;
}
