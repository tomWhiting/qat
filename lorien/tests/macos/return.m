// Native caller of the same Rust margin as Duet. A real window and text
// system, driven one frame at a time without activating the application.
#import <AppKit/AppKit.h>
#include <stdbool.h>
#include <stdint.h>

extern const double *lorien_margin(double, double, double, double, double, double, double);
extern bool lorien_tuck(uint32_t, uint32_t, uint32_t, double);
extern bool lorien_parked(void);
extern bool lorien_reveal(void);
extern const double *lorien_landing(void);
extern void lorien_intervene(void);
extern void lorien_close_margin(void);

static void check(bool ok, const char *what) {
    if (!ok) {
        fprintf(stderr, "Failed: %s\n", what);
        exit(1);
    }
}

@interface Host : NSObject <NSTextViewDelegate>
@property(strong) NSWindow *window;
@property(strong) NSTextView *draft;
@property(strong) NSButton *tuck;
@property(strong) NSButton *peek;
@end

@implementation Host
- (instancetype)init {
    if ((self = [super init])) {
        _window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 1140, 740)
            styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        _draft = [[NSTextView alloc] initWithFrame:NSMakeRect(0, 0, 300, 120)];
        _draft.richText = NO;
        _draft.verticallyResizable = NO;
        _draft.horizontallyResizable = NO;
        _draft.delegate = self;
        _tuck = [NSButton buttonWithTitle:@"Tuck" target:self action:@selector(park:)];
        _peek = [NSButton buttonWithTitle:@"Return" target:self action:@selector(reveal:)];
        [_window.contentView addSubview:_draft];
        [_window.contentView addSubview:_tuck];
        [_window.contentView addSubview:_peek];
    }
    return self;
}
- (void)park:(id)sender {
    NSRange r = _draft.selectedRange;
    check(r.location <= UINT32_MAX && r.length <= UINT32_MAX - r.location, "UTF-16 bounds");
    // AppKit retains the moving end in the live editor. NSRange alone has no direction.
    check(lorien_tuck((uint32_t)r.location, (uint32_t)NSMaxRange(r), 0, 0), "tuck");
    [_window makeFirstResponder:nil];
}
- (void)reveal:(id)sender {
    check(lorien_reveal(), "return accepted");
}
- (void)textDidChange:(NSNotification *)notification {
    lorien_intervene();
}
- (void)frame:(double)t {
    NSSize size = _window.contentView.bounds.size;
    const double *v = lorien_margin(size.width, size.height, 1, 1, 1, 1, t);
    check(v != NULL, "valid frame");
    // AppKit aligns the field on first edit. Use that same pixel grid for every pose.
    NSRect rect = NSMakeRect(v[4], size.height - v[5] - 120, v[6], 120);
    _draft.frame = [_window.contentView backingAlignedRect:rect options:NSAlignAllEdgesNearest];
    _tuck.frame = NSMakeRect(v[4], size.height - v[5] - 160, 80, 32);
    _peek.frame = NSMakeRect(size.width - 80, size.height / 2, 80, 32);
    _peek.hidden = !lorien_parked();
    _draft.editable = _peek.hidden;
    [_window displayIfNeeded];
}
- (void)settle {
    [self frame:lorien_parked() ? 1 : 0];
    const double *p = lorien_landing();
    if (!p) return;
    NSRange saved = NSMakeRange((NSUInteger)p[0], (NSUInteger)(p[1] - p[0]));
    check([_window makeFirstResponder:_draft], "editor focus");
    if (!NSEqualRanges(_draft.selectedRange, saved)) _draft.selectedRange = saved;
}
@end

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
        Host *host = [Host new];
        [host settle];
        NSTextView *d = host.draft;
        check([host.window makeFirstResponder:d], "initial focus");
        NSString *words = @"Keep this backwards.";
        [d insertText:words replacementRange:NSMakeRange(0, 0)];
        d.selectedRange = NSMakeRange(9, 0);
        [d moveWordBackwardAndModifySelection:nil];
        NSRange range = NSMakeRange(5, 4);
        check(NSEqualRanges(d.selectedRange, range), "backwards selection");
        NSRect initial = d.frame;
        [host.tuck performClick:nil];
        [host frame:0.5];
        NSRect mid = d.frame;
        check(mid.origin.x > initial.origin.x && mid.origin.x < 1140, "interior pose");
        [host.peek performClick:nil];
        [host frame:0.5];
        check(NSEqualRects(d.frame, mid), "no jump on reversal");
        [host settle];
        if (!NSEqualRects(d.frame, initial)) NSLog(@"expected %@ actual %@", NSStringFromRect(initial), NSStringFromRect(d.frame));
        check(NSEqualRects(d.frame, initial), "same editor frame");
        check([d.string isEqual:words] && host.window.firstResponder == d, "draft and focus");
        check(NSEqualRanges(d.selectedRange, range), "restored selection");
        [d moveRightAndModifySelection:nil];
        check(NSEqualRanges(d.selectedRange, NSMakeRange(6, 3)), "moving end preserved");
        [host.tuck performClick:nil];
        [host settle];
        check(d.frame.origin.x >= 1140 && !host.peek.hidden, "parked past edge");
        [host.peek performClick:nil];
        [host frame:0.5];
        check([host.window makeFirstResponder:d], "interrupted focus");
        d.selectedRange = NSMakeRange(0, 0);
        [d insertText:@"!" replacementRange:NSMakeRange(NSNotFound, 0)];
        check(NSEqualRanges(d.selectedRange, NSMakeRange(1, 0)), "caret before landing");
        [host settle];
        check([d.string isEqual:@"!Keep this backwards."], "fresh edit");
        check(NSEqualRanges(d.selectedRange, NSMakeRange(1, 0)), "fresh caret");
        check(host.window.firstResponder == d, "fresh focus");
        lorien_close_margin();
        printf("AppKit: x %.1f -> %.1f -> %.1f, backwards 5..9 -> 6..9, edit caret 1\n",
               initial.origin.x, mid.origin.x, d.frame.origin.x);
    }
    return 0;
}
