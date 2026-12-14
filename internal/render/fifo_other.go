//go:build !unix

package render

import "errors"

// mkfifo fails: without named pipes (or /bin/sh), the preview is compiled
// the cold way.
func mkfifo(string) error { return errors.ErrUnsupported }
