package backup

import "golang.org/x/sys/unix"

// clone makes dst a copy-on-write clone of src, which takes no space until
// either changes; APFS only.
func clone(src, dst string) error { return unix.Clonefile(src, dst, 0) }
