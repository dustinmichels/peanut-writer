//go:build !darwin

package main

import "errors"

// trash is macOS-only: elsewhere, cleaning up leaves files where they are
// rather than deleting them for good.
func trash(string) error { return errors.New("moving files to the Trash needs macOS") }
