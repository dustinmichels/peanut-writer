package main

/*
#cgo CFLAGS: -x objective-c
#cgo LDFLAGS: -framework Foundation
#import <Foundation/Foundation.h>
#include <stdlib.h>

// trashItem moves the file at path to the Trash: NULL, or why it couldn't
// (to free).
static char *trashItem(const char *path) {
	@autoreleasepool {
		NSError *err = nil;
		NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
		if ([[NSFileManager defaultManager] trashItemAtURL:url resultingItemURL:nil error:&err]) return NULL;
		return strdup(err.localizedDescription.UTF8String);
	}
}
*/
import "C"

import (
	"errors"
	"unsafe"
)

// trash moves the file at p to the Trash, where it can be put back from.
func trash(p string) error {
	cp := C.CString(p)
	defer C.free(unsafe.Pointer(cp))
	if e := C.trashItem(cp); e != nil {
		defer C.free(unsafe.Pointer(e))
		return errors.New(C.GoString(e))
	}
	return nil
}
