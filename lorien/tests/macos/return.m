// Native caller of the same Rust margin as Duet. A real window and text
// system, driven one frame at a time without activating the application.
#import <AppKit/AppKit.h>
#include "../../bridge/margin.h"

static void check(bool ok, const char *what) {
    if (!ok) {
        fprintf(stderr, "Failed: %s\n", what);
        exit(1);
    }
}

@interface MarginWindow : NSWindow
@end

@implementation MarginWindow
- (BOOL)makeFirstResponder:(NSResponder *)next {
    NSResponder *previous = self.firstResponder;
    BOOL accepted = [super makeFirstResponder:next];
    // During a tuck the bookmark is parked. A normal landing has already
    // consumed it. Only a newer focus choice during return can retire it.
    if (accepted && self.firstResponder != previous) lorien_intervene();
    return accepted;
}
@end

@interface Host : NSObject <NSTextViewDelegate>
@property(strong) NSWindow *window;
@property(strong) NSTextView *draft;
@property(strong) NSButton *tuck;
@property(strong) NSButton *peek;
@end

@implementation Host
- (instancetype)init {
    if ((self = [super init])) {
        _window = [[MarginWindow alloc] initWithContentRect:NSMakeRect(0, 0, 1140, 740)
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
- (void)textViewDidChangeSelection:(NSNotification *)notification {
    // Keyboard selection and caret moves need not change any text.
    if (_window.firstResponder == _draft) lorien_intervene();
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
        [host.tuck performClick:nil];
        [host settle];
        [host.peek performClick:nil];
        [host frame:0.5];
        check([host.window makeFirstResponder:d], "caret-only focus");
        [d moveRight:nil];
        check(NSEqualRanges(d.selectedRange, NSMakeRange(2, 0)), "moved without typing");
        [host settle];
        check(NSEqualRanges(d.selectedRange, NSMakeRange(2, 0)), "caret-only intervention wins");
        check(host.window.firstResponder == d, "focus after caret move");
        NSString *lines = @"First line.\nSecond line.\nLast line.";
        [d insertText:lines replacementRange:NSMakeRange(0, d.string.length)];
        d.selectedRange = NSMakeRange(19, 0);
        for (int i = 0; i < 14; i++) [d moveLeftAndModifySelection:nil];
        check(NSEqualRanges(d.selectedRange, NSMakeRange(5, 14)), "multiline selection");
        [host.tuck performClick:nil];
        [host settle];
        [host.peek performClick:nil];
        [host frame:0.5];
        [host.tuck performClick:nil];
        [host frame:0.75];
        [host.peek performClick:nil];
        [host settle];
        check([d.string isEqual:lines] && host.window.firstResponder == d, "multiline draft and focus");
        check(NSEqualRanges(d.selectedRange, NSMakeRange(5, 14)), "return across lines");
        [d moveRightAndModifySelection:nil];
        check(NSEqualRanges(d.selectedRange, NSMakeRange(6, 13)), "multiline moving end");
        // Another surface can take focus without editing the parked draft.
        NSTextView *other = [[NSTextView alloc] initWithFrame:NSMakeRect(10, 20, 160, 40)];
        [host.window.contentView addSubview:other];
        [host.tuck performClick:nil];
        [host settle];
        [host.peek performClick:nil];
        [host frame:0.5];
        check([host.window makeFirstResponder:other], "second editor available");
        [host settle];
        check(host.window.firstResponder == other, "new focus wins without a text edit");
        check(lorien_landing() == NULL, "no stale return after focus change");
        lorien_close_margin();
        printf("AppKit: x %.1f -> %.1f -> %.1f, backwards 5..9 -> 6..9, edit caret 1, moved caret 2, multiline 5..19 -> 6..19, second editor kept focus\n",
               initial.origin.x, mid.origin.x, d.frame.origin.x);
    }
    return 0;
}
