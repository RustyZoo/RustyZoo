// The folder picker of the iOS build: SDL has no dialog on iOS. Shows the system's document picker
// for a folder; the answer goes to the engine (src/ios.rs) as the folder's path, or NULL when the
// picker was closed or no folder was picked. The access that the picker gives is never given
// up (the engine copies the files it needs once, then never uses the folder again).
#import <UIKit/UIKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

extern void rustyzoo_ios_picked(const char *path);

@interface RZPickerDelegate : NSObject <UIDocumentPickerDelegate>
@end

// The picker holds its delegate weakly.
static RZPickerDelegate *delegate;

@implementation RZPickerDelegate
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    NSURL *url = urls.firstObject;
    if (url != nil) {
        // NO is no failure (a folder in the app's own Documents needs no scope): the engine tries
        // the copy, which reports a folder it cannot read.
        [url startAccessingSecurityScopedResource];
        rustyzoo_ios_picked(url.fileSystemRepresentation);
    } else {
        rustyzoo_ios_picked(NULL);
    }
}

- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller {
    rustyzoo_ios_picked(NULL);
}
@end

// Safe to call from any thread: the picker is shown by the main queue, which the game's event
// loop serves.
void rustyzoo_ios_pick_folder(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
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
            rustyzoo_ios_picked(NULL);
            return;
        }
        delegate = [[RZPickerDelegate alloc] init];
        UIDocumentPickerViewController *picker =
            [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:@[ UTTypeFolder ]];
        picker.delegate = delegate;
        [top presentViewController:picker animated:YES completion:nil];
    });
}
