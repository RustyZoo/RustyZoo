// Whether the app's iCloud container can be used (docs/ios.md): asked at launch and again when the
// account changes; each answer goes to the engine (src/icloud.rs). No account, or iCloud Drive off
// for the app: no identity token. An unsigned build, or iCloud unreachable: no container. Both
// leave iCloud off; the game runs on its local files either way.
#import <Foundation/Foundation.h>

// The states of src/icloud.rs.
#define RZ_NO_ACCOUNT 1
#define RZ_NO_CONTAINER 2
#define RZ_READY 3

extern void rustyzoo_icloud_status(int state, const char *path);

// The answers, in the order of the questions.
static dispatch_queue_t queue;

// On the main thread: the token is read there, the container in the background (it can take a
// while, and is set up by that first call).
static void check(void) {
    BOOL account = NSFileManager.defaultManager.ubiquityIdentityToken != nil;
    dispatch_async(queue, ^{
        if (!account) {
            rustyzoo_icloud_status(RZ_NO_ACCOUNT, NULL);
            return;
        }
        NSURL *url = [NSFileManager.defaultManager URLForUbiquityContainerIdentifier:@"iCloud.com.rustyzoo.game"];
        if (url == nil) {
            NSLog(@"rustyzoo: warning: no iCloud container");
            rustyzoo_icloud_status(RZ_NO_CONTAINER, NULL);
        } else {
            rustyzoo_icloud_status(RZ_READY, url.fileSystemRepresentation);
        }
    });
}

// Safe to call from any thread, once.
void rustyzoo_icloud_start(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        queue = dispatch_queue_create("com.rustyzoo.icloud", DISPATCH_QUEUE_SERIAL);
        [NSNotificationCenter.defaultCenter addObserverForName:NSUbiquityIdentityDidChangeNotification
                                                        object:nil
                                                         queue:NSOperationQueue.mainQueue
                                                    usingBlock:^(__unused NSNotification *note) {
                                                        check();
                                                    }];
        check();
    });
}
