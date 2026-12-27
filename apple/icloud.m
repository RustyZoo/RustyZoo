// Whether the app's iCloud container can be used (docs/ios.md), on iOS and in the Mac App Store
// build: asked at launch, at each return to the foreground (on a Mac, each time the app becomes the
// active one) and when the account changes; each answer goes to the engine (src/icloud.rs),
// which then syncs the saves both ways. No account, or iCloud Drive off for the app: no
// identity token. An unsigned build, or iCloud unreachable: no container. Both leave iCloud off;
// the game runs on its local files either way. Reads and writes of the container go through a
// file coordinator (rustyzoo_icloud_copy, rustyzoo_icloud_versions, rustyzoo_icloud_conflicts). Each answer carries an id of the account made here,
// never the token itself: the engine compares it with the one of its last sync.
#include <errno.h>
#include <string.h>
#include <TargetConditionals.h>
#import <Foundation/Foundation.h>
#if TARGET_OS_IPHONE
#import <UIKit/UIKit.h>
#define RZ_FOREGROUND UIApplicationWillEnterForegroundNotification
#else
#import <AppKit/AppKit.h>
#define RZ_FOREGROUND NSApplicationDidBecomeActiveNotification
#endif

// The states of src/icloud.rs.
#define RZ_NO_ACCOUNT 1
#define RZ_NO_CONTAINER 2
#define RZ_READY 3

// The copy codes of src/icloud.rs.
#define RZ_COPY_FULL 1
#define RZ_COPY_OFFLINE 2
#define RZ_COPY_DEVICE_FULL 3

extern void rustyzoo_icloud_status(int state, const char *path, const char *account);

// The id of the account of `token` (not nil), kept in the app's defaults: a new random one each
// time the token stops being equal to the last one, whose archive is kept beside it only to be
// compared with isEqual:, as Apple documents. A token that does not archive gets a new id each time.
static NSString *account_id(id<NSObject, NSCopying, NSCoding> token) {
    NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
    NSString *account = [defaults stringForKey:@"RZICloudAccount"];
    NSData *kept = [defaults dataForKey:@"RZICloudToken"];
    id last = nil;
    if (kept != nil) {
        NSKeyedUnarchiver *unarchiver = [[NSKeyedUnarchiver alloc] initForReadingFromData:kept error:nil];
        unarchiver.requiresSecureCoding = NO;
        last = [unarchiver decodeObjectForKey:NSKeyedArchiveRootObjectKey];
        [unarchiver finishDecoding];
    }
    if (account != nil && last != nil && [token isEqual:last]) {
        return account;
    }
    account = NSUUID.UUID.UUIDString;
    NSData *data = [NSKeyedArchiver archivedDataWithRootObject:token requiringSecureCoding:NO error:nil];
    if (data == nil) {
        NSLog(@"rustyzoo: warning: the iCloud account token does not archive");
    }
    [defaults setObject:data forKey:@"RZICloudToken"];
    [defaults setObject:account forKey:@"RZICloudAccount"];
    return account;
}

// The answers, in the order of the questions.
static dispatch_queue_t queue;

// On the main thread: the token is read there, the container in the background (it can take a
// while, and is set up by that first call).
static void check(void) {
    id<NSObject, NSCopying, NSCoding> token = NSFileManager.defaultManager.ubiquityIdentityToken;
    NSString *account = token == nil ? nil : account_id(token);
    dispatch_async(queue, ^{
        if (account == nil) {
            rustyzoo_icloud_status(RZ_NO_ACCOUNT, NULL, NULL);
            return;
        }
        NSURL *url = [NSFileManager.defaultManager URLForUbiquityContainerIdentifier:@"iCloud.com.rustyzoo.game"];
        if (url == nil) {
            NSLog(@"rustyzoo: warning: no iCloud container");
            rustyzoo_icloud_status(RZ_NO_CONTAINER, NULL, NULL);
        } else {
            rustyzoo_icloud_status(RZ_READY, url.fileSystemRepresentation, account.UTF8String);
        }
    });
}

// Why a copy (or, `uploading`, an upload) failed, as a copy code: iCloud full, offline, the
// device full, or -1. Out of space is iCloud's quota for an upload, the device's for a copy.
static int why(NSError *error, BOOL uploading) {
    int out_of_space = uploading ? RZ_COPY_FULL : RZ_COPY_DEVICE_FULL;
    for (NSError *e = error; e != nil; e = e.userInfo[NSUnderlyingErrorKey]) {
        NSInteger code = e.code;
        if ([e.domain isEqualToString:NSCocoaErrorDomain]) {
            if (code == NSUbiquitousFileNotUploadedDueToQuotaError) {
                return RZ_COPY_FULL;
            }
            if (code == NSFileWriteOutOfSpaceError) {
                return out_of_space;
            }
            if (code == NSUbiquitousFileUnavailableError || code == NSUbiquitousFileUbiquityServerNotAvailable) {
                return RZ_COPY_OFFLINE;
            }
        } else if ([e.domain isEqualToString:NSPOSIXErrorDomain]) {
            if (code == ENOSPC || code == EDQUOT) {
                return out_of_space;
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
        [NSNotificationCenter.defaultCenter addObserverForName:RZ_FOREGROUND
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
            return why(failed ?: error, NO);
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

// Why the last upload of `path`, a file of the container, failed, as a copy code (with a warning);
// 0 when it did not.
int rustyzoo_icloud_uploaded(const char *path) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
        NSError *upload = nil;
        [url getResourceValue:&upload forKey:NSURLUbiquitousItemUploadingErrorKey error:nil];
        if (upload == nil) {
            return 0;
        }
        NSLog(@"rustyzoo: warning: iCloud: %s not uploaded: %@", path, upload);
        return why(upload, YES);
    }
}

// How many unresolved conflict versions `path`, a file of the container, has; a cheap look.
int rustyzoo_icloud_versions(const char *path) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
        return (int)[NSFileVersion unresolvedConflictVersionsOfItemAtURL:url].count;
    }
}

// Copies each unresolved conflict version of `path`, a file of the container, to `to` followed by
// 0, 1... dated as the version, read in a coordinated read of the version's URL, then marks it
// resolved and removes it: Apple's docs ask to remove a resolved version no longer useful, in a
// coordinated write. `*count` is the number of files written. 0, or a copy code with a warning. It
// waits for the coordinator: never on the main thread.
int rustyzoo_icloud_conflicts(const char *path, const char *to, int *count) {
    @autoreleasepool {
        *count = 0;
        NSFileManager *files = NSFileManager.defaultManager;
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
        if ([NSFileVersion unresolvedConflictVersionsOfItemAtURL:url].count == 0) {
            return 0;
        }
        NSString *prefix = [files stringWithFileSystemRepresentation:to length:strlen(to)];
        NSError *error = nil;
        __block int written = 0;
        __block NSError *failed = nil;
        NSFileCoordinator *coordinator = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
        [coordinator coordinateWritingItemAtURL:url
                                        options:0
                                          error:&error
                                     byAccessor:^(NSURL *writing) {
                                         for (NSFileVersion *version in [NSFileVersion unresolvedConflictVersionsOfItemAtURL:writing]) {
                                             NSError *why = nil;
                                             NSString *file = [prefix stringByAppendingFormat:@"%d", written];
                                             // A version without local contents is read only inside
                                             // a coordinated read of its own URL.
                                             __block NSData *data = nil;
                                             __block NSError *unread = nil;
                                             [coordinator coordinateReadingItemAtURL:version.URL
                                                                             options:0
                                                                               error:&why
                                                                          byAccessor:^(NSURL *reading) {
                                                                              NSError *e = nil;
                                                                              data = [NSData dataWithContentsOfURL:reading options:0 error:&e];
                                                                              unread = e;
                                                                          }];
                                             if (data == nil || ![data writeToFile:file options:NSDataWritingAtomic error:&why]) {
                                                 failed = why ?: unread;
                                                 return;
                                             }
                                             if (version.modificationDate != nil) {
                                                 [files setAttributes:@{NSFileModificationDate : version.modificationDate}
                                                         ofItemAtPath:file
                                                                error:nil];
                                             }
                                             written += 1;
                                             version.resolved = YES;
                                             if (![version removeAndReturnError:&why]) {
                                                 NSLog(@"rustyzoo: warning: iCloud: a version of %s not removed: %@", path, why);
                                             }
                                         }
                                     }];
        *count = written;
        if (failed != nil || error != nil) {
            NSLog(@"rustyzoo: warning: iCloud: the conflict versions of %s not kept: %@", path, failed ?: error);
            return why(failed ?: error, NO);
        }
        return 0;
    }
}
