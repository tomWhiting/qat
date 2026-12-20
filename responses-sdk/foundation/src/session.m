// ARC owns one serial delegate queue per active response. A pooled HTTP
// session can start another task only after Rust releases its previous body.
#import <Foundation/Foundation.h>

typedef struct { const uint8_t *bytes; size_t length; int code; } Part;
enum { End=0, Head=1, Chunk=2, Open=3, Text=4, Binary=5, Sent=6,
       Failed=-1, Timeout=-2, Limit=-3 };

static int failure(NSError *error) {
    if ([error.domain isEqual:NSURLErrorDomain]) {
        if (error.code==NSURLErrorTimedOut) return Timeout;
        if (error.code==NSURLErrorDataLengthExceedsMaximum) return Limit;
    }
    return Failed;
}

@interface ResponsesSession : NSObject <NSURLSessionDataDelegate, NSURLSessionWebSocketDelegate> {
@public
    NSCondition *lock;
    NSURLSession *session;
    NSURLSessionTask *task;
    NSData *pending, *returned, *closeReason;
    int kind, terminal, closeCode;
    BOOL done, sent;
    NSTimeInterval timeout;
}
@end
@implementation ResponsesSession
- (void)publish:(int)code data:(NSData *)data from:(NSURLSessionTask *)source {
    [lock lock];
    // Completion runs on this same serial queue, so a task timeout
    // alone cannot release a producer stalled behind an unread body.
    NSDate *end=nil;
    while (source==task && kind && !done) {
        if (!end) end=[NSDate dateWithTimeIntervalSinceNow:timeout];
        if (![lock waitUntilDate:end] && source==task && kind && !done) {
            done=YES;
            terminal=Timeout;
            [lock broadcast];
            [lock unlock];
            [source cancel];
            return;
        }
    }
    if (source==task && !done) {
        pending=data;
        kind=code;
        [lock broadcast];
    }
    [lock unlock];
}
- (void)finish:(int)code from:(NSURLSessionTask *)source {
    [lock lock];
    if (source==task && !done) {
        done=YES;
        terminal=code;
        [lock broadcast];
    }
    [lock unlock];
}
// Called with lock held. The send acknowledgement never consumes receive data.
- (int)waitForSend:(BOOL)writing {
    NSDate *end=[NSDate dateWithTimeIntervalSinceNow:timeout];
    while (!done && !(writing ? sent : kind)) {
        if (![lock waitUntilDate:end] && !done && !(writing ? sent : kind)) {
            done=YES;
            terminal=Timeout;
            [lock broadcast];
        }
    }
    return writing ? (sent ? Sent : terminal) : (kind ?: terminal);
}
- (void)URLSession:(NSURLSession *)s task:(NSURLSessionTask *)t
    willPerformHTTPRedirection:(NSHTTPURLResponse *)r newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completion {
    completion(nil);
}
- (void)URLSession:(NSURLSession *)s dataTask:(NSURLSessionDataTask *)t
    didReceiveResponse:(NSURLResponse *)response completionHandler:(void (^)(NSURLSessionResponseDisposition))completion {
    NSHTTPURLResponse *http=(NSHTTPURLResponse *)response;
    NSData *head=[NSJSONSerialization dataWithJSONObject:@[@(http.statusCode),http.allHeaderFields] options:0 error:NULL];
    [self publish:Head data:head from:t];
    completion(NSURLSessionResponseAllow);
}
- (void)URLSession:(NSURLSession *)s dataTask:(NSURLSessionDataTask *)t didReceiveData:(NSData *)data {
    if (data.length) [self publish:Chunk data:data from:t];
}
- (void)URLSession:(NSURLSession *)s webSocketTask:(NSURLSessionWebSocketTask *)t didOpenWithProtocol:(NSString *)proto {
    [self publish:Open data:nil from:t];
}
- (void)URLSession:(NSURLSession *)s webSocketTask:(NSURLSessionWebSocketTask *)t
    didCloseWithCode:(NSURLSessionWebSocketCloseCode)code reason:(NSData *)reason {
    [lock lock];
    if (!closeCode) {
        closeCode=(int)code;
        closeReason=[reason copy];
    }
    [lock unlock];
    [self finish:code==NSURLSessionWebSocketCloseCodeNormalClosure ? End : Failed from:t];
}
- (void)URLSession:(NSURLSession *)s task:(NSURLSessionTask *)t didCompleteWithError:(NSError *)error {
    [self finish:error ? failure(error) : End from:t];
}
@end

// A reusable handle is exclusively borrowed. Invalid requests leave it idle.
void *responses_open(void *idle, const void *head, size_t n, const void *body, size_t len, bool ws, double seconds, size_t limit) {
    @autoreleasepool {
        NSArray *args=[NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:head length:n] options:0 error:NULL];
        NSURL *url=[NSURL URLWithString:args[0]];
        if (!url || !url.host.length || url.user || url.password || url.fragment) return NULL;
        NSString *scheme=url.scheme.lowercaseString;
        BOOL local=[url.host isEqual:@"127.0.0.1"];
        if (![scheme isEqual:ws ? @"wss":@"https"] && !(local && [scheme isEqual:ws ? @"ws":@"http"])) return NULL;
        NSMutableURLRequest *r=[NSMutableURLRequest requestWithURL:url];
        r.HTTPMethod=args[1];
        r.timeoutInterval=seconds;
        for (NSArray *pair in args[2]) [r addValue:pair[1] forHTTPHeaderField:pair[0]];
        if (len) r.HTTPBody=[NSData dataWithBytes:body length:len];
        ResponsesSession *p=(__bridge ResponsesSession *)idle;
        if (!p) {
            p=[ResponsesSession new];
            p->lock=[NSCondition new];
            p->timeout=seconds;
            NSURLSessionConfiguration *config=NSURLSessionConfiguration.ephemeralSessionConfiguration;
            config.HTTPCookieStorage=nil;
            config.URLCredentialStorage=nil;
            config.URLCache=nil;
            config.timeoutIntervalForRequest=seconds;
            config.timeoutIntervalForResource=seconds;
            p->session=[NSURLSession sessionWithConfiguration:config delegate:p delegateQueue:nil];
        }
        NSURLSessionTask *next;
        if (ws) {
            NSURLSessionWebSocketTask *t=[p->session webSocketTaskWithRequest:r];
            t.maximumMessageSize=limit;
            next=t;
        } else next=[p->session dataTaskWithRequest:r];
        [p->lock lock];
        p->task=next;
        p->done=NO;
        p->terminal=End;
        [p->lock unlock];
        [next resume];
        return idle ?: (__bridge_retained void *)p;
    }
}

// Only HTTP bodies use this. Invalidate the old task identity before waking
// the delegate so a late chunk or completion cannot enter the next response.
void responses_release_body(void *handle) {
    @autoreleasepool {
        ResponsesSession *p=(__bridge ResponsesSession *)handle;
        [p->lock lock];
        NSURLSessionTask *previous=p->task;
        p->task=nil;
        p->pending=nil;
        p->returned=nil;
        p->kind=0;
        [p->lock broadcast];
        [p->lock unlock];
        [previous cancel];
    }
}

// Rust serializes writers independently of readers.
int responses_send(void *handle, bool binary, const void *bytes, size_t n) {
    @autoreleasepool {
        ResponsesSession *p=(__bridge ResponsesSession *)handle;
        NSURLSessionWebSocketTask *ws=(NSURLSessionWebSocketTask *)p->task;
        NSData *d=[NSData dataWithBytes:bytes length:n];
        NSURLSessionWebSocketMessage *m=binary ? [[NSURLSessionWebSocketMessage alloc] initWithData:d] :
            [[NSURLSessionWebSocketMessage alloc] initWithString:[[NSString alloc] initWithData:d encoding:NSUTF8StringEncoding]];
        [p->lock lock];
        p->sent=NO;
        if (!p->done) {
            [ws sendMessage:m completionHandler:^(NSError *error){
                if (error) [p finish:failure(error) from:ws];
                else {
                    [p->lock lock];
                    if (!p->done) p->sent=YES;
                    [p->lock broadcast];
                    [p->lock unlock];
                }
            }];
        }
        int code=[p waitForSend:YES];
        [p->lock unlock];
        if (code==Timeout) [ws cancel];
        return code;
    }
}

// One reader holds the returned NSData until its next read or HTTP release.
Part responses_next(void *handle, bool receive) {
    @autoreleasepool {
        ResponsesSession *p=(__bridge ResponsesSession *)handle;
        [p->lock lock];
        if (receive && !p->done) {
            NSURLSessionWebSocketTask *ws=(NSURLSessionWebSocketTask *)p->task;
            [ws receiveMessageWithCompletionHandler:^(NSURLSessionWebSocketMessage *m,NSError *error){
                // A receive may report the peer close before didCloseWithCode.
                if (error && ws.closeCode!=NSURLSessionWebSocketCloseCodeInvalid)
                    [p URLSession:p->session webSocketTask:ws didCloseWithCode:ws.closeCode reason:ws.closeReason];
                else if (error) [p finish:failure(error) from:ws];
                else if (m.string) [p publish:Text data:[m.string dataUsingEncoding:NSUTF8StringEncoding] from:ws];
                else [p publish:Binary data:m.data from:ws];
            }];
        }
        int code=[p waitForSend:NO];
        p->returned=p->pending;
        p->pending=nil;
        p->kind=0;
        [p->lock broadcast];
        [p->lock unlock];
        if (code==Timeout) [p->task cancel];
        return (Part){p->returned.bytes,p->returned.length,code};
    }
}
Part responses_peer_close(void *handle) {
    @autoreleasepool {
        ResponsesSession *p=(__bridge ResponsesSession *)handle;
        [p->lock lock];
        Part info={p->closeReason.bytes,p->closeReason.length,p->closeCode};
        [p->lock unlock];
        return info;
    }
}
void responses_cancel(void *handle) {
    @autoreleasepool {
        ResponsesSession *p=(__bridge ResponsesSession *)handle;
        [p finish:End from:p->task];
        [p->task cancel];
    }
}
void responses_drop(void *handle) {
    @autoreleasepool {
        ResponsesSession *p=(__bridge_transfer ResponsesSession *)handle;
        [p finish:End from:p->task];
        [p->session invalidateAndCancel];
    }
}
