// The real native bridge, with only the network endpoints replaced.
#import "../src/session.m"
#import <assert.h>

@interface LocalReply : NSURLProtocol
@end
@implementation LocalReply
+ (BOOL)canInitWithRequest:(NSURLRequest *)request { return YES; }
+ (NSURLRequest *)canonicalRequestForRequest:(NSURLRequest *)request { return request; }
- (void)startLoading {
    NSURL *url=self.request.URL;
    NSHTTPURLResponse *head=[[NSHTTPURLResponse alloc] initWithURL:url statusCode:200 HTTPVersion:@"HTTP/1.1" headerFields:@{}];
    [self.client URLProtocol:self didReceiveResponse:head cacheStoragePolicy:NSURLCacheStorageNotAllowed];
    [self.client URLProtocol:self didLoadData:[url.path dataUsingEncoding:NSUTF8StringEncoding]];
    [self.client URLProtocolDidFinishLoading:self];
}
- (void)stopLoading {}
@end

static ResponsesSession *fixture(void) {
    ResponsesSession *p=[ResponsesSession new];
    p->lock=[NSCondition new];
    p->timeout=2;
    return p;
}

static void http(void) {
    ResponsesSession *p=fixture();
    NSURLSessionConfiguration *cfg=NSURLSessionConfiguration.ephemeralSessionConfiguration;
    cfg.protocolClasses=@[LocalReply.class];
    p->session=[NSURLSession sessionWithConfiguration:cfg delegate:p delegateQueue:nil];
    void *h=(__bridge_retained void *)p;
    NSURLSessionTask *old=nil;
    for (NSString *path in @[@"abandon", @"fresh"]) {
        NSData *head=[NSJSONSerialization dataWithJSONObject:@[[@"https://offline.invalid/" stringByAppendingString:path],@"GET",@[]] options:0 error:NULL];
        assert(responses_open(h,head.bytes,head.length,NULL,0,false,2,0)==h);
        assert(responses_next(h,false).code==Head);
        if (old) {
            [p finish:Failed from:old];
            [p publish:Chunk data:[NSData data] from:old];
            Part part=responses_next(h,false);
            assert(part.code==Chunk && part.length==6 && !memcmp(part.bytes,"/fresh",6));
            assert(responses_next(h,false).code==End);
        }
        old=p->task;
        responses_release_body(h);
    }
    responses_drop(h);
}

typedef void (^Read)(NSURLSessionWebSocketMessage *,NSError *);
@interface Peer : NSObject {
@public
    dispatch_semaphore_t reading;
    Read reply;
    int sends;
}
@end
@implementation Peer
- (void)cancel { reply=nil; }
- (void)receiveMessageWithCompletionHandler:(Read)completion {
    reply=[completion copy];
    dispatch_semaphore_signal(reading);
}
- (void)sendMessage:(NSURLSessionWebSocketMessage *)message completionHandler:(void (^)(NSError *))completion {
    assert([message.string isEqual:@"hello"]);
    sends++;
    Read deliver=reply;
    reply=nil;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT,0), ^{
        deliver([[NSURLSessionWebSocketMessage alloc] initWithString:@"reply"],nil);
        completion(nil);
    });
}
@end

static void waitFor(dispatch_semaphore_t signal) {
    assert(!dispatch_semaphore_wait(signal,dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC*3)));
}
static void duplex(void) {
    ResponsesSession *p=fixture();
    Peer *peer=[Peer new];
    peer->reading=dispatch_semaphore_create(0);
    p->task=(id)peer;
    void *h=(__bridge_retained void *)p;
    dispatch_semaphore_t read=dispatch_semaphore_create(0);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT,0), ^{
        Part part=responses_next(h,true);
        assert(part.code==Text && part.length==5 && !memcmp(part.bytes,"reply",5));
        assert(responses_next(h,true).code==End);
        dispatch_semaphore_signal(read);
    });
    waitFor(peer->reading);
    assert(responses_send(h,false,"hello",5)==Sent);
    waitFor(peer->reading);
    responses_cancel(h);
    waitFor(read);
    assert(responses_send(h,false,"hello",5)!=Sent && peer->sends==1);
    responses_drop(h);
}

static void peerClose(void) {
    ResponsesSession *p=fixture();
    Peer *peer=[Peer new];
    p->task=(id)peer;
    void *h=(__bridge_retained void *)p;
    NSData *reason=[@"expired" dataUsingEncoding:NSUTF8StringEncoding];
    [p URLSession:NSURLSession.sharedSession webSocketTask:(id)peer didCloseWithCode:1008 reason:reason];
    assert(responses_next(h,true).code==Failed);
    Part close=responses_peer_close(h);
    assert(close.code==1008 && close.length==7 && !memcmp(close.bytes,"expired",7));
    assert(responses_send(h,false,"hello",5)!=Sent && peer->sends==0);
    responses_drop(h);
}

// A retained body that nobody reads must eventually free its delegate queue.
static void backpressure(void) {
    ResponsesSession *p=fixture();
    p->timeout=0.01;
    Peer *peer=[Peer new];
    p->task=(id)peer;
    void *h=(__bridge_retained void *)p;
    [p publish:Chunk data:[NSData data] from:p->task];
    dispatch_semaphore_t released=dispatch_semaphore_create(0);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT,0), ^{
        [p publish:Chunk data:[NSData data] from:(id)peer];
        dispatch_semaphore_signal(released);
    });
    waitFor(released);
    assert(responses_next(h,false).code==Chunk);
    assert(responses_next(h,false).code==Timeout);
    responses_drop(h);
}

static void deadline(void) {
    ResponsesSession *p=fixture();
    p->timeout=0.005;
    Peer *peer=[Peer new];
    peer->reading=dispatch_semaphore_create(0);
    p->task=(id)peer;
    void *h=(__bridge_retained void *)p;
    assert(responses_next(h,true).code==Timeout);
    assert(responses_send(h,false,"hello",5)==Timeout && peer->sends==0);
    responses_drop(h);
}

int main(void) {
    @autoreleasepool {
        http();
        duplex();
        peerClose();
        deadline();
        backpressure();
    }
}
