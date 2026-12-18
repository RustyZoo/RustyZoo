// Game Center sign-in of the Apple store builds, iOS and the Mac App Store build (src/gamecenter.rs).
// Called only once the player has turned it on in the launcher: nothing here runs while it is off.
// GameKit calls the handler at once and again when the local player changes; a sign-in screen it
// hands over is shown over the game's window. Each answer carries the player's alias only.
#include <TargetConditionals.h>
#import <GameKit/GameKit.h>

// The answers of src/gamecenter.rs.
#define RZ_SIGNED_IN 1
#define RZ_NOT_SIGNED_IN 2
#define RZ_FAILED 3

extern void rustyzoo_gamecenter_status(int state, const char *alias);

#if TARGET_OS_IPHONE
#import <UIKit/UIKit.h>
typedef UIViewController RZController;

// Shows `controller` over the view controller on top of the key window.
static void present(RZController *controller) {
    UIViewController *top = nil;
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:UIWindowScene.class]) {
            continue;
        }
        for (UIWindow *window in ((UIWindowScene *)scene).windows) {
            if (window.isKeyWindow) {
                top = window.rootViewController;
            }
        }
    }
    while (top.presentedViewController != nil) {
        top = top.presentedViewController;
    }
    if (top == nil) {
        NSLog(@"rustyzoo: warning: Game Center: no window to show the sign-in");
        rustyzoo_gamecenter_status(RZ_NOT_SIGNED_IN, NULL);
        return;
    }
    [top presentViewController:controller animated:YES completion:nil];
}
#else
#import <AppKit/AppKit.h>
typedef NSViewController RZController;

// Shows `controller` in Game Center's dialog, over the game's window.
static void present(RZController *controller) {
    GKDialogController *dialog = GKDialogController.sharedDialogController;
    dialog.parentWindow = NSApp.keyWindow != nil ? NSApp.keyWindow : NSApp.mainWindow;
    if (![dialog presentViewController:(NSViewController<GKViewController> *)controller]) {
        NSLog(@"rustyzoo: warning: Game Center: the sign-in does not show");
        rustyzoo_gamecenter_status(RZ_NOT_SIGNED_IN, NULL);
    }
}
#endif

void rustyzoo_gamecenter_sign_in(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        GKLocalPlayer.localPlayer.authenticateHandler = ^(RZController *controller, NSError *error) {
            dispatch_async(dispatch_get_main_queue(), ^{
                GKLocalPlayer *player = GKLocalPlayer.localPlayer;
                if (controller != nil) {
                    present(controller);
                } else if (player.isAuthenticated) {
                    rustyzoo_gamecenter_status(RZ_SIGNED_IN, player.alias.UTF8String);
                } else if (error == nil || ([error.domain isEqualToString:GKErrorDomain] &&
                                            (error.code == GKErrorCancelled || error.code == GKErrorNotAuthenticated))) {
                    rustyzoo_gamecenter_status(RZ_NOT_SIGNED_IN, NULL);
                } else {
                    NSLog(@"rustyzoo: warning: Game Center: %@", error.localizedDescription);
                    rustyzoo_gamecenter_status(RZ_FAILED, NULL);
                }
            });
        };
    });
}
