package main

import (
	"encoding/json"
	"strings"
	"testing"
)

func sample(t *testing.T) string {
	t.Helper()
	return repository(t, map[string]string{
		"go.mod":                  "module example.com/root\n",
		"services/go.work":        "go 1.24\n\nuse (\n\t./api\n\t./core\n)\n",
		"services/go.work.sum":    "golang.org/x/sync v0.10.0 h1:a=\n",
		"services/api/go.mod":     "module example.com/api\n\nrequire (\n\texample.com/core v0.0.0\n\texample.com/tools v0.0.0\n\tgolang.org/x/text v0.21.0\n)\n\nreplace example.com/tools => ../../tools/lint\n",
		"services/api/go.sum":     "golang.org/x/text v0.21.0 h1:b=\r\ngolang.org/x/text v0.21.0/go.mod h1:c=\r\n",
		"services/core/go.mod":    "module example.com/core\n",
		"tools/lint/go.mod":       "module example.com/tools\n",
		"cmd/go.mod":              "module example.com/cmd\n\nrequire example.com/api v1.0.0\n",
		"web/go.mod":              "module example.com/web\n",
		"services/api/main.go":    "package main\n",
		"services/core/core.go":   "package core\n",
		"tools/lint/lint.go":      "package lint\n",
		"cmd/vendor/x/y/go.mod":   "module example.com/vendored\n",
		"services/empty/go.mod":   "go 1.24\n",
		"services/empty/empty.go": "package empty\n",
	})
}

func started(t *testing.T, root string, settings string) *plugin {
	t.Helper()
	current := &plugin{}
	rootJSON, _ := json.Marshal(root)
	params := `{"protocol":1,"axle":"0.0.0","root":` + string(rootJSON) + `,"settings":` + settings + `}`
	if _, err := current.handle("initialize", json.RawMessage(params)); err != nil {
		t.Fatal(err)
	}
	return current
}

func ask(t *testing.T, current *plugin, method, params string) string {
	t.Helper()
	answer, err := current.handle(method, json.RawMessage(params))
	if err != nil {
		t.Fatal(err)
	}
	text, err := json.Marshal(answer)
	if err != nil {
		t.Fatal(err)
	}
	return string(text)
}

func TestFindsModulesWithTheirDependenciesAndVersions(t *testing.T) {
	current := started(t, sample(t), "{}")
	got := ask(t, current, "discover", `{"projects":[{"name":"web","folder":"web"}]}`)
	want := `{"lockfiles":["services/api/go.sum","services/go.work.sum"],"projects":[` +
		`{"name":"example.com/cmd","folder":"cmd","dependencies":[],"lockfile":[]},` +
		`{"name":"example.com/api","folder":"services/api","dependencies":["example.com/core","example.com/tools"],` +
		`"lockfile":[{"name":"golang.org/x/sync","version":"v0.10.0"},{"name":"golang.org/x/text","version":"v0.21.0"}]},` +
		`{"name":"example.com/core","folder":"services/core","dependencies":[],"lockfile":[{"name":"golang.org/x/sync","version":"v0.10.0"}]},` +
		`{"name":"example.com/tools","folder":"tools/lint","dependencies":[],"lockfile":[]}]}`
	if got != want {
		t.Errorf("got\n%s\nwant\n%s", got, want)
	}
}

func TestAddsBuildTestLintFormatAndDevWithTheInputsGoReads(t *testing.T) {
	current := started(t, sample(t), "{}")
	ask(t, current, "discover", `{"projects":[{"name":"web","folder":"web"}]}`)
	got := ask(t, current, "tasks", `{"projects":[{"name":"example.com/api","folder":"services/api"},{"name":"example.com/tools","folder":"tools/lint"},{"name":"web","folder":"web"}]}`)
	settings := func(inputs, before, after string) string {
		return `"settings":{` + before + `"env":["GOFLAGS","GOOS","GOARCH","GOAMD64","GOARM","GOARM64","GOEXPERIMENT","GOTOOLCHAIN","GOWORK","CGO_*"],` +
			`"inputs":` + inputs + `,"outputs":[],` +
			`"passThroughEnv":["GOPATH","GOROOT","GOCACHE","GOMODCACHE","GOENV","GOPROXY","GOPRIVATE","GONOPROXY","GONOSUMDB","GOSUMDB","GOINSECURE"]` + after + `}`
	}
	inWorkspace := `["default","^default","{root}/services/go.work"]`
	byItself := `["default","^default"]`
	workspace := settings(inWorkspace, "", "")
	alone := settings(byItself, "", "")
	want := `{"tasks":[` +
		`{"project":"example.com/api","name":"build","command":"go build ./...",` + workspace + `},` +
		`{"project":"example.com/api","name":"test","command":"go test ./...",` + workspace + `},` +
		`{"project":"example.com/api","name":"lint","command":"go vet ./...",` + workspace + `},` +
		`{"project":"example.com/api","name":"format","command":"go fmt ./...",` + settings(inWorkspace, `"cache":false,`, "") + `},` +
		`{"project":"example.com/api","name":"dev","command":"go run .",` + settings(inWorkspace, "", `,"persistent":true`) + `},` +
		`{"project":"example.com/tools","name":"build","command":"go build ./...",` + alone + `},` +
		`{"project":"example.com/tools","name":"test","command":"go test ./...",` + alone + `},` +
		`{"project":"example.com/tools","name":"lint","command":"go vet ./...",` + alone + `},` +
		`{"project":"example.com/tools","name":"format","command":"go fmt ./...",` + settings(byItself, `"cache":false,`, "") + `}]}`
	if got != want {
		t.Errorf("got\n%s\nwant\n%s", got, want)
	}
}

func TestTakesItsTasksFromItsSettings(t *testing.T) {
	var settings map[string]any
	_ = json.Unmarshal([]byte(`{"tasks":{"build":false,"test":{"cache":false},"lint":false,"format":false,"dev":false,"vet":"vet ./...","race":{"run":"test -race ./...","outputs":["coverage.out"]}}}`), &settings)
	tasks, err := tasksFrom(settings)
	if err != nil {
		t.Fatal(err)
	}
	shown := []string{}
	for _, chosen := range tasks {
		text, _ := json.Marshal(chosen.settings)
		shown = append(shown, chosen.name+" go "+chosen.run+" "+string(text))
	}
	want := `test go test ./... {"cache":false}|race go test -race ./... {"outputs":["coverage.out"]}|vet go vet ./... {}`
	if got := strings.Join(shown, "|"); got != want {
		t.Errorf("got %s", got)
	}
}

func TestRefusesSettingsItCannotUse(t *testing.T) {
	for settings, message := range map[string]string{
		`{"tasks":[]}`:                      "tasks in its settings has to be a table of task names",
		`{"tasks":{"test":3}}`:              "the task test in its settings has to be a go command",
		`{"tasks":{"test":true}}`:           "the task test in its settings",
		`{"tasks":{"vet":{"cache":false}}}`: "the task vet in its settings",
		`{"tasks":{"vet":" "}}`:             "the task vet in its settings",
	} {
		var parsed map[string]any
		_ = json.Unmarshal([]byte(settings), &parsed)
		if _, err := tasksFrom(parsed); err == nil || !strings.HasPrefix(err.Error(), message) {
			t.Errorf("%s gave %v", settings, err)
		}
	}
	if _, err := (&plugin{}).handle("initialize", json.RawMessage(`{"settings":{}}`)); err == nil {
		t.Error("initialize without a root was accepted")
	}
}
