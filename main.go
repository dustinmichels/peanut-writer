package main

import (
	"embed"
	"log"
	"path/filepath"
	"strings"
	"time"

	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"
	"github.com/wailsapp/wails/v3/pkg/updater"

	"peanut-writer/internal/citations"
)

const appName = "Peanut Writer"

// appID keys the single-instance lock; testing.go changes it for the
// side-by-side test copy.
var appID = "com.dustinmichels.peanutwriter"

// The built editor, embedded into the binary.
//
//go:embed all:frontend/dist
var assets embed.FS

// buildVersion is the release tag (v1.2.3), set at link time by
// scripts/package.sh; "dev" in other builds.
var buildVersion = "dev"

// appVersion is the app's version: 1.2.3 in a release, else "dev".
var appVersion = strings.TrimPrefix(buildVersion, "v")

func main() {
	// Restart & Apply (update.go) reruns the app to swap in the update once
	// this copy has quit; that run does only the swap, and exits.
	updater.HandleHelperMode()

	docs := newDocService()
	app := application.New(application.Options{
		Name:        appName,
		Description: "A friendly writer for documents with figures, tables and cross-references",
		Services: []application.Service{
			application.NewService(docs),
			// The citation manager: delete this line (and its frontend, see
			// frontend/src/features/citations) to go without it.
			application.NewService(citations.New(docs.bibFile)),
		},
		Assets: application.AssetOptions{Handler: application.AssetFileServerFS(assets), Middleware: docs.servePages},
		Mac:    application.MacOptions{ApplicationShouldTerminateAfterLastWindowClosed: true},
		// Server mode (screenshots, mise run perf): the first preview of a
		// 3 MB document takes longer than the default 30s to answer.
		Server: application.ServerOptions{WriteTimeout: 5 * time.Minute},
		// Documents opened from the file manager or the command line.
		FileAssociations: []string{packageExt},
		ShouldQuit:       docs.shouldQuit,
		SingleInstance: &application.SingleInstanceOptions{
			UniqueID: appID,
			// A second launch (from the command line: Finder sends files to
			// this one) shows a window, opening the document it was given.
			OnSecondInstanceLaunch: func(d application.SecondInstanceData) {
				if len(d.Args) > 1 && strings.EqualFold(filepath.Ext(strings.TrimRight(d.Args[1], `/\`)), packageExt) {
					p := d.Args[1]
					if !filepath.IsAbs(p) {
						p = filepath.Join(d.WorkingDir, p)
					}
					docs.openedWithFile(p)
				} else if w := docs.current(); w != nil {
					w.window.UnMinimise()
					w.window.Focus()
				}
			},
		},
	})
	docs.app = app
	app.Event.OnApplicationEvent(events.Common.ApplicationOpenedWithFile, func(e *application.ApplicationEvent) {
		docs.openedWithFile(e.Context().Filename())
	})
	docs.updates = startUpdates(app, docs)
	app.Menu.Set(menu(app, docs, docs.updates))
	docs.newWindow("")

	if err := app.Run(); err != nil {
		log.Fatal(err)
	}
}

// menu builds the menu bar. File and Edit commands go to the focused
// window's editor as "menu" events, so they act on its state (and its undo
// history). With updates (builds of a release), the app menu has Check for
// Updates….
func menu(app *application.App, docs *DocService, updates *updates) *application.Menu {
	send := func(action string) func(*application.Context) {
		return func(*application.Context) { docs.toCurrent("menu", action) }
	}
	m := app.Menu.New()
	if updates != nil {
		// The standard app menu (application.AppMenu), plus Check for Updates….
		a := m.AddSubmenu(appName)
		a.AddRole(application.About)
		a.Add("Check for Updates…").OnClick(func(*application.Context) { go updates.check(true) })
		a.AddSeparator()
		a.AddRole(application.ServicesMenu)
		a.AddSeparator()
		a.AddRole(application.Hide)
		a.AddRole(application.HideOthers)
		a.AddRole(application.UnHide)
		a.AddSeparator()
		a.AddRole(application.Quit)
	} else {
		m.AddRole(application.AppMenu)
	}

	file := m.AddSubmenu("File")
	file.Add("New").SetAccelerator("CmdOrCtrl+N").OnClick(send("new"))
	file.Add("New Window").SetAccelerator("CmdOrCtrl+Shift+N").OnClick(func(*application.Context) { docs.NewWindow() })
	file.Add("Open…").SetAccelerator("CmdOrCtrl+O").OnClick(send("open"))
	file.Add("Open Recent…").SetAccelerator("CmdOrCtrl+Shift+O").OnClick(send("recent"))
	docs.menu, docs.recentMenu = m, file.AddSubmenu("Open Recent")
	docs.fillRecentMenu()
	file.Add("Browse Recent Documents…").OnClick(send("browseRecent"))
	file.AddSeparator()
	file.Add("Save").SetAccelerator("CmdOrCtrl+S").OnClick(send("save"))
	file.Add("Save As…").SetAccelerator("CmdOrCtrl+Shift+S").OnClick(send("saveAs"))
	file.AddSeparator()
	file.Add("Export as PDF…").SetAccelerator("CmdOrCtrl+E").OnClick(send("exportPdf"))
	file.Add("Export as Word…").SetAccelerator("CmdOrCtrl+Shift+E").OnClick(send("exportDocx"))
	file.Add("Export as Web Page").SetAccelerator("CmdOrCtrl+Alt+E").OnClick(send("exportHtml"))
	file.Add("Sync Files").SetAccelerator("CmdOrCtrl+Shift+Y").OnClick(send("syncFiles"))
	file.AddSeparator()
	file.Add("Settings…").SetAccelerator("CmdOrCtrl+,").OnClick(send("settings"))
	file.AddSeparator()
	file.Add("Close Window").SetAccelerator("CmdOrCtrl+W").OnClick(func(*application.Context) { docs.closeWindow() })

	edit := m.AddSubmenu("Edit")
	edit.Add("Undo").SetAccelerator("CmdOrCtrl+Z").OnClick(send("undo"))
	edit.Add("Redo").SetAccelerator("CmdOrCtrl+Shift+Z").OnClick(send("redo"))
	edit.AddSeparator()
	edit.AddRole(application.Cut)
	edit.AddRole(application.Copy)
	edit.AddRole(application.Paste)
	edit.AddRole(application.SelectAll)
	edit.AddSeparator()
	edit.Add("Find…").SetAccelerator("CmdOrCtrl+F").OnClick(send("find"))

	view := m.AddSubmenu("View")
	view.Add("Zoom In").SetAccelerator("CmdOrCtrl+=").OnClick(send("zoomIn"))
	view.Add("Zoom Out").SetAccelerator("CmdOrCtrl+-").OnClick(send("zoomOut"))
	view.Add("Actual Size").SetAccelerator("CmdOrCtrl+0").OnClick(send("zoomReset"))
	view.AddSeparator()
	view.Add("Show Markdown").SetAccelerator("CmdOrCtrl+/").OnClick(send("markdown"))
	view.Add("Outline").SetAccelerator("CmdOrCtrl+Shift+B").OnClick(send("outline"))
	view.Add("Focus Outline").SetAccelerator("CmdOrCtrl+Alt+O").OnClick(send("outlineFocus"))
	view.Add("Focus on Section").SetAccelerator("CmdOrCtrl+Shift+F").OnClick(send("focusSection"))
	view.Add("Outline: Fewer Levels").SetAccelerator("CmdOrCtrl+Alt+[").OnClick(send("outlineFewer"))
	view.Add("Outline: More Levels").SetAccelerator("CmdOrCtrl+Alt+]").OnClick(send("outlineMore"))
	view.Add("Versions").OnClick(send("versions"))
	view.Add("Preview").SetAccelerator("CmdOrCtrl+R").OnClick(send("preview"))
	view.Add("All Panes").SetAccelerator("CmdOrCtrl+Alt+Y").OnClick(send("allPanes"))
	view.AddSeparator()
	view.Add("Command Palette…").SetAccelerator("CmdOrCtrl+Shift+P").OnClick(send("commands"))
	view.Add("Go to Heading…").SetAccelerator("CmdOrCtrl+P").OnClick(send("goto"))

	m.AddRole(application.WindowMenu)
	help := m.AddSubmenu("Help")
	help.Add("Welcome Guide").OnClick(send("welcome"))
	help.Add("Markdown Cheat Sheet").OnClick(send("cheatsheet"))
	help.Add("Keyboard Shortcuts").SetAccelerator("CmdOrCtrl+Alt+/").OnClick(send("shortcuts"))
	help.Add("Documentation").OnClick(send("docs"))
	help.AddSeparator()
	help.Add("About Peanut Writer").OnClick(send("about"))
	return m
}
