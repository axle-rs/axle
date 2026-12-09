package main

import (
	"path"
	"slices"
	"strings"
)

type modFile struct {
	module   string
	requires []string
	replaces map[string]string
	uses     []string
}

type resolved struct {
	Name    string `json:"name"`
	Version string `json:"version"`
}

func fields(line string) []string {
	if comment := strings.Index(line, "//"); comment >= 0 {
		line = line[:comment]
	}
	words := strings.Fields(line)
	for position, word := range words {
		words[position] = strings.Trim(word, "\"`")
	}
	return words
}

func local(target string) bool {
	return strings.HasPrefix(target, "./") || strings.HasPrefix(target, "../") ||
		strings.HasPrefix(target, ".\\") || strings.HasPrefix(target, "..\\") ||
		path.IsAbs(target) || (len(target) > 2 && target[1] == ':')
}

func (file *modFile) directive(verb string, words []string) {
	switch {
	case verb == "module" && len(words) > 0:
		file.module = words[0]
	case verb == "require" && len(words) > 0:
		file.requires = append(file.requires, words[0])
	case verb == "use" && len(words) > 0:
		file.uses = append(file.uses, strings.ReplaceAll(words[0], "\\", "/"))
	case verb == "replace":
		arrow := slices.Index(words, "=>")
		if arrow > 0 && arrow+1 < len(words) && local(words[arrow+1]) {
			file.replaces[words[0]] = strings.ReplaceAll(words[arrow+1], "\\", "/")
		}
	}
}

func parseModFile(text string) modFile {
	file := modFile{replaces: map[string]string{}}
	block := ""
	for _, line := range strings.Split(text, "\n") {
		words := fields(line)
		switch {
		case len(words) == 0:
		case block != "" && words[0] == ")":
			block = ""
		case block != "":
			file.directive(block, words)
		case len(words) == 2 && words[1] == "(":
			block = words[0]
		default:
			file.directive(words[0], words[1:])
		}
	}
	return file
}

func parseSum(text string) []resolved {
	found := []resolved{}
	for _, line := range strings.Split(text, "\n") {
		words := strings.Fields(line)
		if len(words) == 3 && !strings.HasSuffix(words[1], "/go.mod") {
			found = append(found, resolved{words[0], words[1]})
		}
	}
	return found
}
