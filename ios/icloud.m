// Whether the app's iCloud container can be used (docs/ios.md): asked at launch, at each return to
// the foreground and when the account changes; each answer goes to the engine (src/icloud.rs),
// which then syncs the saves both ways. No account, or iCloud Drive off for the app: no
// identity token. An unsigned build, or iCloud unreachable: no container. Both leave iCloud off;
// the game runs on its local files either way. Reads and writes of the container go through a
// file coordinator (rustyzoo_icloud_copy).
#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>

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
        [NSNotificationCenter.defaultCenter addObserverForName:UIApplicationWillEnterForegroundNotification
                                                        object:nil
                                                         queue:NSOperationQueue.mainQueue
                                                    usingBlock:^(__unused NSNotification *note) {
                                                        check();
                                                    }];
        check();
    });
}

// Copies `from` over `to` (one of them in the container) as one coordinated read and write that
// keeps the file's date: 0, or -1 with a warning. It waits for the coordinator, and for the download
// of a container file not downloaded yet: never on the main thread.
int rustyzoo_icloud_copy(const char *from, const char *to) {
    @autoreleasepool {
        NSFileManager *files = NSFileManager.defaultManager;
        NSURL *source = [NSURL fileURLWithFileSystemRepresentation:from isDirectory:NO relativeToURL:nil];
        NSURL *target = [NSURL fileURLWithFileSystemRepresentation:to isDirectory:NO relativeToURL:nil];
        NSError *error = nil;
        __block BOOL done = NO;
        __block NSError *failed = nil;
        NSFileCoordinator *coordinator = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
        [coordinator coordinateReadingItemAtURL:source
                                        options:0
                               writingItemAtURL:target
                                        options:NSFileCoordinatorWritingForReplacing
                                          error:&error
                                     byAccessor:^(NSURL *reading, NSURL *writing) {
                                         NSError *why = nil;
                                         NSData *data = [NSData dataWithContentsOfURL:reading options:0 error:&why];
                                         NSDate *date = [files attributesOfItemAtPath:reading.path error:nil][NSFileModificationDate];
                                         done = data != nil && [data writeToURL:writing options:NSDataWritingAtomic error:&why];
                                         failed = why;
                                         if (done && date != nil) {
                                             [files setAttributes:@{NSFileModificationDate : date}
                                                     ofItemAtPath:writing.path
                                                            error:nil];
                                         }
                                     }];
        if (!done) {
            NSLog(@"rustyzoo: warning: iCloud: %s not copied: %@", to, failed ?: error);
            return -1;
        }
        return 0;
    }
}

// Starts the download of `path`, a file of the container not downloaded yet; a failure is a warning.
void rustyzoo_icloud_download(const char *path) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
        NSError *error = nil;
        if (![NSFileManager.defaultManager startDownloadingUbiquitousItemAtURL:url error:&error]) {
            NSLog(@"rustyzoo: warning: iCloud: %s not downloaded: %@", path, error);
        }
    }
}
