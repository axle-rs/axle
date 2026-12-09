package main

import (
	"io/fs"
	"os"
	"os/exec"
	"path"
	"path/filepath"
	"slices"
	"strings"
)

var skipped = []string{".git", ".axle", "node_modules", "vendor", "testdata"}

func join(folder, name string) string {
	if folder == "" {
		return name
	}
	return folder + "/" + name
}

func parent(file string) string {
	folder := path.Dir(file)
	if folder == "." {
		return ""
	}
	return folder
}

func inside(file, folder string) bool {
	return folder == "" || file == folder || strings.HasPrefix(file, folder+"/")
}

func wanted(file, name string) bool {
	parts := strings.Split(file, "/")
	if parts[len(parts)-1] != name {
		return false
	}
	for _, part := range parts[:len(parts)-1] {
		if slices.Contains(skipped, part) {
			return false
		}
	}
	return true
}

func tracked(root, name string) ([]string, bool) {
	command := exec.Command("git", "ls-files", "--cached", "--others", "--exclude-standard", "-z")
	command.Dir = root
	listed, err := command.Output()
	if err != nil {
		return nil, false
	}
	found := []string{}
	for _, file := range strings.Split(string(listed), "\x00") {
		if file == "" || !wanted(file, name) {
			continue
		}
		if info, err := os.Stat(filepath.Join(root, filepath.FromSlash(file))); err == nil && info.Mode().IsRegular() {
			found = append(found, file)
		}
	}
	slices.Sort(found)
	return slices.Compact(found), true
}

func listed(root, name string) []string {
	if found, ok := tracked(root, name); ok {
		return found
	}
	found := []string{}
	_ = filepath.WalkDir(root, func(file string, entry fs.DirEntry, err error) error {
		if err != nil {
			return nil
		}
		if entry.IsDir() && file != root && slices.Contains(skipped, entry.Name()) {
			return filepath.SkipDir
		}
		if entry.Type().IsRegular() && entry.Name() == name {
			if relative, err := filepath.Rel(root, file); err == nil {
				found = append(found, filepath.ToSlash(relative))
			}
		}
		return nil
	})
	slices.Sort(found)
	return found
}
