package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path"
	"path/filepath"
	"slices"
	"strings"
)

const protocol = 1

var (
	watch          = []string{"**/go.mod", "**/go.sum", "**/go.work", "**/go.work.sum", "**/.gitignore"}
	defaults       = [][2]string{{"build", "build ./..."}, {"test", "test ./..."}, {"lint", "vet ./..."}, {"format", "fmt ./..."}, {"dev", "run ."}}
	env            = []string{"GOFLAGS", "GOOS", "GOARCH", "GOAMD64", "GOARM", "GOARM64", "GOEXPERIMENT", "GOTOOLCHAIN", "GOWORK", "CGO_*"}
	passThroughEnv = []string{"GOPATH", "GOROOT", "GOCACHE", "GOMODCACHE", "GOENV", "GOPROXY", "GOPRIVATE", "GONOPROXY", "GONOSUMDB", "GOSUMDB", "GOINSECURE"}
)

type task struct {
	name     string
	run      string
	settings map[string]any
}

type module struct {
	name        string
	folder      string
	file        modFile
	workspace   string
	inWorkspace bool
}

type known struct {
	Name   string `json:"name"`
	Folder string `json:"folder"`
}

type project struct {
	Name         string     `json:"name"`
	Folder       string     `json:"folder"`
	Dependencies []string   `json:"dependencies"`
	Lockfile     []resolved `json:"lockfile"`
}

type inferred struct {
	Project  string         `json:"project"`
	Name     string         `json:"name"`
	Command  string         `json:"command"`
	Settings map[string]any `json:"settings"`
}

type plugin struct {
	root  string
	tasks []task
	found map[string]module
}

func tasksFrom(settings map[string]any) ([]task, error) {
	given := map[string]any{}
	if listed, ok := settings["tasks"]; ok {
		table, isTable := listed.(map[string]any)
		if !isTable {
			return nil, errors.New("tasks in its settings has to be a table of task names")
		}
		given = table
	}
	type candidate struct {
		name     string
		fallback any
	}
	candidates := []candidate{}
	for _, pair := range defaults {
		candidates = append(candidates, candidate{pair[0], pair[1]})
	}
	added := []string{}
	for name := range given {
		if !slices.ContainsFunc(defaults, func(pair [2]string) bool { return pair[0] == name }) {
			added = append(added, name)
		}
	}
	slices.Sort(added)
	for _, name := range added {
		candidates = append(candidates, candidate{name, given[name]})
	}
	chosen := []task{}
	for _, candidate := range candidates {
		wrong := fmt.Errorf("the task %s in its settings has to be a go command such as \"test -race ./...\", a table with one in run, or false", candidate.name)
		value, ok := given[candidate.name]
		if !ok {
			value = candidate.fallback
		}
		chosenTask := task{name: candidate.name, settings: map[string]any{}}
		switch value := value.(type) {
		case bool:
			if value {
				return nil, wrong
			}
			continue
		case string:
			chosenTask.run = value
		case map[string]any:
			run, hasRun := value["run"]
			if !hasRun {
				run = candidate.fallback
			}
			text, isText := run.(string)
			if !isText {
				return nil, wrong
			}
			chosenTask.run = text
			for key, setting := range value {
				if key != "run" {
					chosenTask.settings[key] = setting
				}
			}
		default:
			return nil, wrong
		}
		chosenTask.run = strings.TrimSpace(chosenTask.run)
		if chosenTask.run == "" {
			return nil, wrong
		}
		chosen = append(chosen, chosenTask)
	}
	return chosen, nil
}

func read(root, file string) (string, error) {
	text, err := os.ReadFile(filepath.Join(root, filepath.FromSlash(file)))
	if err != nil {
		return "", fmt.Errorf("couldn't read %s: %w", file, err)
	}
	return strings.ReplaceAll(string(text), "\r\n", "\n"), nil
}

func resolve(folder, target string) (string, bool) {
	joined := path.Clean(path.Join(folder, target))
	if joined == "." {
		return "", true
	}
	return joined, joined != ".." && !strings.HasPrefix(joined, "../") && !path.IsAbs(joined)
}

func modules(root string) ([]module, map[string]modFile, error) {
	workspaces := map[string]modFile{}
	for _, file := range listed(root, "go.work") {
		text, err := read(root, file)
		if err != nil {
			return nil, nil, err
		}
		workspaces[parent(file)] = parseModFile(text)
	}
	found := []module{}
	for _, file := range listed(root, "go.mod") {
		text, err := read(root, file)
		if err != nil {
			return nil, nil, err
		}
		parsed := parseModFile(text)
		if parsed.module == "" {
			continue
		}
		current := module{name: parsed.module, folder: parent(file), file: parsed}
		nearest, hasNearest := "", false
		for folder := range workspaces {
			if inside(current.folder, folder) && (!hasNearest || len(folder) > len(nearest)) {
				nearest, hasNearest = folder, true
			}
		}
		if hasNearest {
			for _, use := range workspaces[nearest].uses {
				if folder, ok := resolve(nearest, use); ok && folder == current.folder {
					current.workspace, current.inWorkspace = nearest, true
				}
			}
		}
		found = append(found, current)
	}
	return found, workspaces, nil
}

func dependencies(current module, all []module, workspaces map[string]modFile) []string {
	byFolder := map[string]module{}
	for _, other := range all {
		byFolder[other.folder] = other
	}
	replaced := map[string]string{}
	add := func(folder string, replaces map[string]string) {
		for from, target := range replaces {
			if resolvedFolder, ok := resolve(folder, target); ok {
				replaced[from] = resolvedFolder
			}
		}
	}
	add(current.folder, current.file.replaces)
	if current.inWorkspace {
		add(current.workspace, workspaces[current.workspace].replaces)
	}
	names := []string{}
	for _, required := range current.file.requires {
		for _, other := range all {
			if other.name == required && current.inWorkspace && other.inWorkspace && other.workspace == current.workspace {
				names = append(names, other.name)
			}
		}
		if folder, ok := replaced[required]; ok {
			if other, exists := byFolder[folder]; exists {
				names = append(names, other.name)
			}
		}
	}
	names = slices.DeleteFunc(names, func(name string) bool { return name == current.name })
	slices.Sort(names)
	return slices.Compact(names)
}

func (plugin *plugin) versions(current module) ([]resolved, []string, error) {
	sums := []string{join(current.folder, "go.sum")}
	if current.inWorkspace {
		sums = append(sums, join(current.workspace, "go.work.sum"))
	}
	versions := []resolved{}
	present := []string{}
	for _, sum := range sums {
		if _, err := os.Stat(filepath.Join(plugin.root, filepath.FromSlash(sum))); err != nil {
			continue
		}
		text, err := read(plugin.root, sum)
		if err != nil {
			return nil, nil, err
		}
		versions = append(versions, parseSum(text)...)
		present = append(present, sum)
	}
	slices.SortFunc(versions, func(a, b resolved) int {
		return strings.Compare(a.Name+" "+a.Version, b.Name+" "+b.Version)
	})
	return slices.Compact(versions), present, nil
}

func (plugin *plugin) initialize(params json.RawMessage) (any, error) {
	var given struct {
		Root     string         `json:"root"`
		Settings map[string]any `json:"settings"`
	}
	if err := json.Unmarshal(params, &given); err != nil || given.Root == "" {
		return nil, errors.New("initialize has no root")
	}
	tasks, err := tasksFrom(given.Settings)
	if err != nil {
		return nil, err
	}
	plugin.root, plugin.tasks = given.Root, tasks
	return map[string]any{"protocol": protocol, "capabilities": []string{"discover", "tasks"}, "watch": watch}, nil
}

func projectsOf(params json.RawMessage) []known {
	var given struct {
		Projects []known `json:"projects"`
	}
	_ = json.Unmarshal(params, &given)
	return given.Projects
}

func (plugin *plugin) discover(params json.RawMessage) (any, error) {
	taken := map[string]bool{"": true}
	for _, project := range projectsOf(params) {
		taken[project.Folder] = true
	}
	all, workspaces, err := modules(plugin.root)
	if err != nil {
		return nil, err
	}
	all = slices.DeleteFunc(all, func(current module) bool { return taken[current.folder] })
	plugin.found = map[string]module{}
	projects := []project{}
	lockfiles := []string{}
	for _, current := range all {
		versions, present, err := plugin.versions(current)
		if err != nil {
			return nil, err
		}
		lockfiles = append(lockfiles, present...)
		plugin.found[current.folder] = current
		projects = append(projects, project{current.name, current.folder, dependencies(current, all, workspaces), versions})
	}
	slices.Sort(lockfiles)
	return map[string]any{"projects": projects, "lockfiles": slices.Compact(lockfiles)}, nil
}

func inputs(current module) []string {
	found := []string{"default", "^default"}
	if current.inWorkspace {
		found = append(found, "{root}/"+join(current.workspace, "go.work"))
	}
	return found
}

func runnable(root, folder string) bool {
	text, err := os.ReadFile(filepath.Join(root, filepath.FromSlash(folder), "main.go"))
	return err == nil && strings.Contains(string(text), "package main")
}

func (plugin *plugin) tasksFor(params json.RawMessage) (any, error) {
	tasks := []inferred{}
	for _, project := range projectsOf(params) {
		current, ok := plugin.found[project.Folder]
		if !ok {
			continue
		}
		for _, chosen := range plugin.tasks {
			if chosen.name == "dev" && !runnable(plugin.root, current.folder) {
				continue
			}
			settings := map[string]any{
				"inputs":         inputs(current),
				"outputs":        []string{},
				"env":            env,
				"passThroughEnv": passThroughEnv,
			}
			switch chosen.name {
			case "dev":
				settings["persistent"] = true
			case "format":
				settings["cache"] = false
			}
			for key, value := range chosen.settings {
				settings[key] = value
			}
			tasks = append(tasks, inferred{current.name, chosen.name, "go " + chosen.run, settings})
		}
	}
	return map[string]any{"tasks": tasks}, nil
}

func (plugin *plugin) handle(method string, params json.RawMessage) (any, error) {
	switch method {
	case "initialize":
		return plugin.initialize(params)
	case "discover":
		return plugin.discover(params)
	case "tasks":
		return plugin.tasksFor(params)
	case "shutdown":
		return nil, nil
	default:
		return nil, errUnknownMethod
	}
}
