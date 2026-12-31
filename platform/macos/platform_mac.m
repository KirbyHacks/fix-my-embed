#define _DARWIN_C_SOURCE
#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
#include <dispatch/dispatch.h>
#include <fcntl.h>
#include <limits.h>
#include <signal.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

#define QCAP 32
#define FME_EVENT_TOGGLE 1
#define FME_EVENT_SHOW 2
#define FME_EVENT_QUIT 3

static int g_queue[QCAP];
static int g_qhead;
static int g_qtail;
static NSStatusItem *g_item;
static id g_delegate;
static int g_lock_fd = -1;

static void push_event(int ev) {
    int next = (g_qtail + 1) % QCAP;
    if (next == g_qhead) return;
    g_queue[g_qtail] = ev;
    g_qtail = next;
}

static int pop_event(void) {
    if (g_qhead == g_qtail) return 0;
    int ev = g_queue[g_qhead];
    g_qhead = (g_qhead + 1) % QCAP;
    return ev;
}

static char *dup_utf8(const uint8_t *bytes, size_t len) {
    char *out = (char *)malloc(len + 1u);
    if (!out) return NULL;
    if (len) memcpy(out, bytes, len);
    out[len] = 0;
    return out;
}

@interface FmeStatusDelegate : NSObject
@end

@implementation FmeStatusDelegate
- (void)openPanel:(id)sender {
    (void)sender;
    push_event(FME_EVENT_SHOW);
}
- (void)togglePanel:(id)sender {
    (void)sender;
    push_event(FME_EVENT_TOGGLE);
}
- (void)quit:(id)sender {
    (void)sender;
    push_event(FME_EVENT_QUIT);
}
@end

static NSMenuItem *menu_item(NSString *title, SEL action, NSInteger tag) {
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:action keyEquivalent:@""];
    item.target = g_delegate;
    item.tag = tag;
    return item;
}

int32_t fme_plat_tray_init(void) {
    if (g_item) return 1;
    if (!NSApp) [NSApplication sharedApplication];
    g_delegate = [[FmeStatusDelegate alloc] init];

    g_item = [[NSStatusBar systemStatusBar] statusItemWithLength:NSStatusItemSquareLength];
    if (!g_item) return 0;
    g_item.button.toolTip = @"fix my embed";
    g_item.button.title = @"↗";
    g_item.button.target = g_delegate;
    g_item.button.action = @selector(togglePanel:);

    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"fix my embed"];
    [menu addItem:menu_item(@"Open fix my embed", @selector(openPanel:), FME_EVENT_SHOW)];
    [menu addItem:[NSMenuItem separatorItem]];
    [menu addItem:menu_item(@"Quit", @selector(quit:), FME_EVENT_QUIT)];
    g_item.menu = menu;
    g_qhead = 0;
    g_qtail = 0;
    return 1;
}

static NSImage *image_from_rgba(const uint8_t *rgba, size_t len, uint32_t w, uint32_t h) {
    if (!rgba || w == 0u || h == 0u || w > 256u || h > 256u) return nil;
    size_t pixels = (size_t)w * (size_t)h;
    if (pixels > SIZE_MAX / 4u || len < pixels * 4u) return nil;
    NSBitmapImageRep *rep = [[NSBitmapImageRep alloc]
        initWithBitmapDataPlanes:NULL
        pixelsWide:(NSInteger)w
        pixelsHigh:(NSInteger)h
        bitsPerSample:8
        samplesPerPixel:4
        hasAlpha:YES
        isPlanar:NO
        colorSpaceName:NSDeviceRGBColorSpace
        bitmapFormat:NSBitmapFormatAlphaNonpremultiplied
        bytesPerRow:(NSInteger)w * 4
        bitsPerPixel:32];
    if (!rep || !rep.bitmapData) return nil;
    for (size_t i = 0; i < pixels; i++) {
        rep.bitmapData[i * 4u + 0u] = rgba[i * 4u + 0u];
        rep.bitmapData[i * 4u + 1u] = rgba[i * 4u + 1u];
        rep.bitmapData[i * 4u + 2u] = rgba[i * 4u + 2u];
        rep.bitmapData[i * 4u + 3u] = rgba[i * 4u + 3u];
    }
    NSImage *image = [[NSImage alloc] initWithSize:NSMakeSize((CGFloat)w, (CGFloat)h)];
    [image addRepresentation:rep];
    image.template = YES;
    return image;
}

int32_t fme_plat_tray_set_icon(const uint8_t *rgba, size_t len, uint32_t w, uint32_t h) {
    if (!g_item || !g_item.button) return 0;
    NSImage *image = image_from_rgba(rgba, len, w, h);
    if (!image) return 0;
    image.size = NSMakeSize(18.0, 18.0);
    g_item.button.image = image;
    g_item.button.title = @"";
    return 1;
}

int32_t fme_plat_tray_set_tooltip(const uint8_t *text, size_t len) {
    if (!g_item || !g_item.button) return 0;
    NSString *tip = [[NSString alloc] initWithBytes:text length:len encoding:NSUTF8StringEncoding];
    g_item.button.toolTip = tip.length ? tip : @"fix my embed";
    return 1;
}

int32_t fme_plat_tray_poll(void) {
    return (int32_t)pop_event();
}

void fme_plat_tray_destroy(void) {
    if (g_item) {
        [[NSStatusBar systemStatusBar] removeStatusItem:g_item];
        g_item = nil;
    }
    g_delegate = nil;
    if (g_lock_fd >= 0) {
        flock(g_lock_fd, LOCK_UN);
        close(g_lock_fd);
        g_lock_fd = -1;
    }
}

int32_t fme_plat_single_instance(void) {
    if (g_lock_fd >= 0) return 1;
    NSString *path = [NSTemporaryDirectory() stringByAppendingPathComponent:@"dev.rlow.fixmyembed.lock"];
    g_lock_fd = open(path.fileSystemRepresentation, O_CREAT | O_RDWR, 0600);
    if (g_lock_fd < 0) return 1;
    if (flock(g_lock_fd, LOCK_EX | LOCK_NB) == 0) return 1;
    close(g_lock_fd);
    g_lock_fd = -1;
    return 0;
}

int32_t fme_plat_message(const uint8_t *title, size_t tn, const uint8_t *text, size_t xn, int32_t kind) {
    NSString *t = [[NSString alloc] initWithBytes:title length:tn encoding:NSUTF8StringEncoding] ?: @"fix my embed";
    NSString *x = [[NSString alloc] initWithBytes:text length:xn encoding:NSUTF8StringEncoding] ?: @"";
    NSAlert *alert = [[NSAlert alloc] init];
    alert.messageText = t;
    alert.informativeText = x;
    [alert addButtonWithTitle:@"OK"];
    if (kind == 1 || kind == 2) [alert addButtonWithTitle:@"Cancel"];
    NSModalResponse response = [alert runModal];
    return response == NSAlertFirstButtonReturn ? 1 : 0;
}

int32_t fme_plat_create_shortcut(const uint8_t *lnk, size_t ln, const uint8_t *target, size_t tn,
                                 const uint8_t *args, size_t an, const uint8_t *cwd, size_t cn,
                                 const uint8_t *desc, size_t dn) {
    (void)lnk; (void)ln; (void)target; (void)tn; (void)args; (void)an;
    (void)cwd; (void)cn; (void)desc; (void)dn;
    return 1;
}

int32_t fme_plat_replace_file(const uint8_t *new_path, size_t nn, const uint8_t *target, size_t tn) {
    char *src = dup_utf8(new_path, nn);
    char *dst = dup_utf8(target, tn);
    if (!src || !dst) {
        free(src); free(dst);
        return 0;
    }
    int ok = rename(src, dst) == 0;
    free(src);
    free(dst);
    return ok ? 1 : 0;
}

int32_t fme_plat_chmod_exec(const uint8_t *path, size_t n) {
    char *p = dup_utf8(path, n);
    if (!p) return 0;
    int ok = chmod(p, 0755) == 0;
    free(p);
    return ok ? 1 : 0;
}

int32_t fme_plat_wait_pid(uint32_t pid, uint32_t timeout_ms) {
    (void)timeout_ms;
    return pid == 0u || kill((pid_t)pid, 0) == 0 ? 1 : 0;
}

void fme_plat_delete_later(const uint8_t *path, size_t n) {
    char *p = dup_utf8(path, n);
    if (!p) return;
    unlink(p);
    free(p);
}

int32_t fme_plat_reduced_motion(void) {
    return [[NSUserDefaults standardUserDefaults] boolForKey:@"reduceMotion"] ? 1 : 0;
}

int32_t fme_plat_activate_window(void) {
    for (NSWindow *window in NSApp.windows) {
        if ([window.title isEqualToString:@"fix my embed"]) {
            [NSApp activateIgnoringOtherApps:YES];
            [window makeKeyAndOrderFront:nil];
            return 1;
        }
    }
    return 0;
}

int32_t fme_plat_clear_backdrop(void) {
    return 1;
}

int32_t fme_plat_has_overlay(void) {
    return 0;
}

int32_t fme_plat_overlay_extract(const uint8_t *target, size_t n) {
    (void)target;
    (void)n;
    return 0;
}

int32_t fme_plat_request_quit(void) {
    push_event(FME_EVENT_QUIT);
    return 1;
}

int32_t fme_plat_prefer_software(void) {
    return 1;
}

int32_t fme_plat_clipboard_write(const uint8_t *utf8, size_t len) {
    if (!utf8 && len > 0u) return 0;
    NSString *text = [[NSString alloc] initWithBytes:utf8 length:len encoding:NSUTF8StringEncoding];
    if (!text) return 0;
    NSPasteboard *pasteboard = [NSPasteboard generalPasteboard];
    [pasteboard clearContents];
    return [pasteboard setString:text forType:NSPasteboardTypeString] ? 1 : 0;
}

uint32_t fme_plat_clipboard_read(uint8_t *out, size_t cap) {
    NSString *text = [[NSPasteboard generalPasteboard] stringForType:NSPasteboardTypeString];
    if (!text || text.length == 0) return 0u;
    NSData *data = [text dataUsingEncoding:NSUTF8StringEncoding];
    if (!data || data.length > UINT32_MAX) return 0u;
    uint32_t needed = (uint32_t)data.length;
    if (!out || cap < data.length) return needed;
    memcpy(out, data.bytes, data.length);
    return needed;
}

int32_t fme_plat_panel_origin(float w, float h, float *out, size_t out_len) {
    if (!out || out_len < 2u) return 0;
    NSRect anchor = NSZeroRect;
    if (g_item.button.window) {
        anchor = [g_item.button.window convertRectToScreen:g_item.button.frame];
    }
    if (NSIsEmptyRect(anchor)) {
        NSScreen *screen = [NSScreen mainScreen];
        anchor = screen ? screen.visibleFrame : NSMakeRect(0, 0, 1440, 900);
    }
    out[0] = NSMidX(anchor) - w * 0.5f;
    out[1] = NSMinY(anchor) - h - 8.0f;
    return 1;
}
