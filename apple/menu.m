// The macOS menu bar of the game (src/macos.rs). SDL makes the application menu and a Window menu
// (Close, Minimize, Zoom, full screen; AppKit adds the list of the windows); this adds a Help menu
// with one link and, in a build that updates itself, "Check for Updates..." under About.
#import <AppKit/AppKit.h>

extern void rustyzoo_macos_check_updates(void);

@interface RZMenuTarget : NSObject
@property(copy) NSURL *url;
@end

@implementation RZMenuTarget
- (void)openHelp:(id)sender {
    [NSWorkspace.sharedWorkspace openURL:self.url];
}

- (void)checkForUpdates:(id)sender {
    rustyzoo_macos_check_updates();
}
@end

// The items hold their target weakly.
static RZMenuTarget *target;

// Whether the first language of the system is French.
bool rustyzoo_macos_french(void) {
    return [NSLocale.preferredLanguages.firstObject hasPrefix:@"fr"];
}

// Shows `text` in an alert, from any thread.
void rustyzoo_macos_notice(const char *text) {
    NSString *message = [NSString stringWithUTF8String:text];
    dispatch_async(dispatch_get_main_queue(), ^{
        NSAlert *alert = [[NSAlert alloc] init];
        alert.messageText = message;
        [alert runModal];
    });
}

// Adds the menus once SDL has made its own, which it does when the application starts up (SDL
// quits and starts again, the menu bar stays). `check` is NULL when the build does not update.
void rustyzoo_macos_menu(const char *help, const char *site, const char *url, const char *check) {
    NSString *helpTitle = [NSString stringWithUTF8String:help];
    NSString *siteTitle = [NSString stringWithUTF8String:site];
    NSString *checkTitle = check ? [NSString stringWithUTF8String:check] : nil;
    NSURL *siteURL = [NSURL URLWithString:[NSString stringWithUTF8String:url]];
    [NSNotificationCenter.defaultCenter
        addObserverForName:NSApplicationDidFinishLaunchingNotification
                    object:nil
                     queue:nil
                usingBlock:^(NSNotification *__unused note) {
                    NSMenu *bar = NSApp.mainMenu;
                    if (bar == nil) {
                        return;
                    }
                    target = [[RZMenuTarget alloc] init];
                    target.url = siteURL;
                    NSMenuItem *top = [[NSMenuItem alloc] initWithTitle:helpTitle action:nil keyEquivalent:@""];
                    NSMenu *menu = [[NSMenu alloc] initWithTitle:helpTitle];
                    NSMenuItem *item = [menu addItemWithTitle:siteTitle action:@selector(openHelp:) keyEquivalent:@""];
                    item.target = target;
                    top.submenu = menu;
                    [bar addItem:top];
                    NSApp.helpMenu = menu;
                    NSMenu *app = [bar itemAtIndex:0].submenu;
                    if (checkTitle != nil && app != nil) {
                        NSMenuItem *check = [[NSMenuItem alloc] initWithTitle:checkTitle
                                                                       action:@selector(checkForUpdates:)
                                                                keyEquivalent:@""];
                        check.target = target;
                        // Under "About", before the first separator.
                        [app insertItem:check atIndex:MIN(1, (NSInteger)app.numberOfItems)];
                    }
                }];
}
