// Whether the app's iCloud container can be used (docs/ios.md): asked at launch, at each return to
// the foreground and when the account changes; each answer goes to the engine (src/icloud.rs),
// which then syncs the saves both ways. No account, or iCloud Drive off for the app: no
// identity token. An unsigned build, or iCloud unreachable: no container. Both leave iCloud off;
// the game runs on its local files either way. Reads and writes of the container go through a
// file coordinator (rustyzoo_icloud_copy). Each answer carries the SHA-256 of the archived token,
// never the token itself: the engine compares it with the one of its last sync.
#import <CommonCrypto/CommonDigest.h>
#include <errno.h>
#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>

// The states of src/icloud.rs.
#define RZ_NO_ACCOUNT 1
#define RZ_NO_CONTAINER 2
#define RZ_READY 3

// The copy codes of src/icloud.rs.
#define RZ_COPY_FULL 1
#define RZ_COPY_OFFLINE 2

extern void rustyzoo_icloud_status(int state, const char *path, const char *account);

// The SHA-256 of the archived identity token in lowercase hex, or nil with no token (or none
// that archives).
static NSString *account_hash(id<NSObject, NSCopying, NSCoding> token) {
    if (token == nil) {
        return nil;
    }
    NSData *data = [NSKeyedArchiver archivedDataWithRootObject:token requiringSecureCoding:NO error:nil];
    if (data == nil) {
        NSLog(@"rustyzoo: warning: the iCloud account token does not archive");
        return nil;
    }
    unsigned char digest[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(data.bytes, (CC_LONG)data.length, digest);
    NSMutableString *hex = [NSMutableString stringWithCapacity:2 * CC_SHA256_DIGEST_LENGTH];
    for (int i = 0; i < CC_SHA256_DIGEST_LENGTH; i++) {
        [hex appendFormat:@"%02x", digest[i]];
    }
    return hex;
}

// The answers, in the order of the questions.
static dispatch_queue_t queue;

// On the main thread: the token is read there, the container in the background (it can take a
// while, and is set up by that first call).
static void check(void) {
    id<NSObject, NSCopying, NSCoding> token = NSFileManager.defaultManager.ubiquityIdentityToken;
    BOOL account = token != nil;
    NSString *hash = account_hash(token);
    dispatch_async(queue, ^{
        if (!account) {
            rustyzoo_icloud_status(RZ_NO_ACCOUNT, NULL, NULL);
            return;
        }
        NSURL *url = [NSFileManager.defaultManager URLForUbiquityContainerIdentifier:@"iCloud.com.rustyzoo.game"];
        if (url == nil) {
            NSLog(@"rustyzoo: warning: no iCloud container");
            rustyzoo_icloud_status(RZ_NO_CONTAINER, NULL, NULL);
        } else {
            rustyzoo_icloud_status(RZ_READY, url.fileSystemRepresentation, hash.UTF8String);
        }
    });
}

// Why a copy failed, as a copy code: full, offline, or -1.
static int why(NSError *error) {
    for (NSError *e = error; e != nil; e = e.userInfo[NSUnderlyingErrorKey]) {
        NSInteger code = e.code;
        if ([e.domain isEqualToString:NSCocoaErrorDomain]) {
            if (code == NSFileWriteOutOfSpaceError || code == NSUbiquitousFileNotUploadedDueToQuotaError) {
                return RZ_COPY_FULL;
            }
            if (code == NSUbiquitousFileUnavailableError || code == NSUbiquitousFileUbiquityServerNotAvailable) {
                return RZ_COPY_OFFLINE;
            }
        } else if ([e.domain isEqualToString:NSPOSIXErrorDomain]) {
            if (code == ENOSPC || code == EDQUOT) {
                return RZ_COPY_FULL;
            }
            if (code == ENETDOWN || code == ENETUNREACH || code == ETIMEDOUT) {
                return RZ_COPY_OFFLINE;
            }
        } else if ([e.domain isEqualToString:NSURLErrorDomain]) {
            return RZ_COPY_OFFLINE;
        }
    }
    return -1;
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
// keeps the file's date: 0, or a copy code with a warning. It waits for the coordinator, and for the download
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
            return why(failed ?: error);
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
