package main

import (
	"reflect"
	"testing"
)

func TestWorksWithFoldersRelativeToTheRoot(t *testing.T) {
	if join("", "go.mod") != "go.mod" || join("services/api", "go.mod") != "services/api/go.mod" {
		t.Error("join")
	}
	if parent("services/api/go.mod") != "services/api" || parent("go.mod") != "" {
		t.Error("parent")
	}
	if !inside("services/api", "") || !inside("services/api", "services") || inside("services-old/api", "services") {
		t.Error("inside")
	}
}

func TestFindsFilesByNameLeavingOutWhatGitIgnores(t *testing.T) {
	root := repository(t, map[string]string{
		".gitignore":                     "generated/\n",
		"go.mod":                         "",
		"services/api/go.mod":            "",
		"services/api/vendor/x/go.mod":   "",
		"services/api/testdata/a/go.mod": "",
		"generated/b/go.mod":             "",
		"web/node_modules/c/go.mod":      "",
	})
	everything := []string{"generated/b/go.mod", "go.mod", "services/api/go.mod"}
	if got := listed(root, "go.mod"); !reflect.DeepEqual(got, everything) {
		t.Errorf("without Git got %v", got)
	}
	gitInit(t, root)
	if got := listed(root, "go.mod"); !reflect.DeepEqual(got, []string{"go.mod", "services/api/go.mod"}) {
		t.Errorf("with Git got %v", got)
	}
}
