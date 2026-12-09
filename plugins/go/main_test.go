package main

import (
	"bytes"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

const runAsPlugin = "AXLE_PLUGIN_GO_RUN_MAIN"

func TestMain(m *testing.M) {
	if os.Getenv(runAsPlugin) != "" {
		main()
		os.Exit(0)
	}
	os.Exit(m.Run())
}

func TestSpeaksTheProtocolOnStandardInputAndOutput(t *testing.T) {
	root := filepath.Join(repository(t, map[string]string{"café/api/go.mod": "module example.com/api\n"}), "café")
	gitInit(t, root)
	rootJSON, _ := json.Marshal(root)
	input := strings.Join([]string{
		`{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocol":1,"axle":"0","root":` + string(rootJSON) + `,"settings":{}}}`,
		`{"jsonrpc":"2.0","id":2,"method":"discover","params":{"projects":[]}}`,
		`{"jsonrpc":"2.0","id":3,"method":"shutdown"}`,
		`{"jsonrpc":"2.0","method":"exit"}`,
	}, "\n") + "\n"
	command := exec.Command(os.Args[0], "-test.run=^$")
	command.Env = append(os.Environ(), runAsPlugin+"=1")
	command.Stdin = strings.NewReader(input)
	output, err := command.Output()
	if err != nil {
		t.Fatal(err)
	}
	if bytes.Contains(output, []byte("\r")) {
		t.Error("the answers have carriage returns")
	}
	want := strings.Join([]string{
		`{"jsonrpc":"2.0","id":1,"result":{"capabilities":["discover","tasks"],"protocol":1,"watch":["**/go.mod","**/go.sum","**/go.work","**/go.work.sum","**/.gitignore"]}}`,
		`{"jsonrpc":"2.0","id":2,"result":{"lockfiles":[],"projects":[{"name":"example.com/api","folder":"api","dependencies":[],"lockfile":[]}]}}`,
		`{"jsonrpc":"2.0","id":3,"result":null}`,
	}, "\n") + "\n"
	if string(output) != want {
		t.Errorf("got\n%s\nwant\n%s", output, want)
	}
}
