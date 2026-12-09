package main

import (
	"reflect"
	"testing"
)

const goMod = `module example.com/api // the API

go 1.24

require example.com/core v0.0.0

require (
	// a comment
	example.com/web v1.2.0 // indirect
	"golang.org/x/text" v0.21.0
)

replace example.com/core => ../core

replace (
	example.com/web v1.2.0 => ..\web
	golang.org/x/text => golang.org/x/text v0.22.0
)

exclude example.com/old v1.0.0
`

func TestReadsTheDirectivesOfGoModInBothForms(t *testing.T) {
	parsed := parseModFile(goMod)
	want := modFile{
		module:   "example.com/api",
		requires: []string{"example.com/core", "example.com/web", "golang.org/x/text"},
		replaces: map[string]string{"example.com/core": "../core", "example.com/web": "../web"},
	}
	if !reflect.DeepEqual(parsed, want) {
		t.Errorf("got %#v", parsed)
	}
}

func TestReadsTheUseDirectivesOfGoWork(t *testing.T) {
	parsed := parseModFile("go 1.24\n\nuse ./api\nuse (\n\t./core\n\t../shared // outside\n)\n")
	if !reflect.DeepEqual(parsed.uses, []string{"./api", "./core", "../shared"}) {
		t.Errorf("got %#v", parsed.uses)
	}
}

func TestReadsTheVersionsWhoseCodeGoSumChecked(t *testing.T) {
	sum := "golang.org/x/text v0.21.0 h1:abc=\ngolang.org/x/text v0.21.0/go.mod h1:def=\ngolang.org/x/mod v0.20.0/go.mod h1:ghi=\n"
	want := []resolved{{"golang.org/x/text", "v0.21.0"}}
	if got := parseSum(sum); !reflect.DeepEqual(got, want) {
		t.Errorf("got %#v", got)
	}
}
