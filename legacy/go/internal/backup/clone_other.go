//go:build !darwin

package backup

import "errors"

// clone is macOS-only (APFS clones); elsewhere files are copied.
func clone(string, string) error { return errors.ErrUnsupported }
