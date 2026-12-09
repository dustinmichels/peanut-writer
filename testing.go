//go:build testing

package main

// `mise run install:testing` builds with -tags testing, so "Peanut Testing"
// runs beside an installed Peanut Writer instead of handing off to it.
func init() { appID += ".testing" }
