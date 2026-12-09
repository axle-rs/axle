package main

import (
	"encoding/json"
	"errors"
	"strings"
	"testing"
)

func TestAnswersEachRequestOnItsOwnLine(t *testing.T) {
	input := strings.Join([]string{
		`{"jsonrpc":"2.0","id":1,"method":"echo","params":["é<>"]}`,
		``,
		`{"jsonrpc":"2.0","method":"echo"}`,
		`{"jsonrpc":"2.0","id":"two","method":"fail"}`,
		`{"jsonrpc":"2.0","id":3,"method":"dependencies"}`,
		`{"jsonrpc":"2.0","id":4,"method":["echo"]}`,
		`[1,2]`,
		`not json`,
		`{"jsonrpc":"2.0","method":"exit"}`,
		`{"jsonrpc":"2.0","id":5,"method":"echo"}`,
	}, "\n")
	var output strings.Builder
	err := serve(strings.NewReader(input), &output, func(method string, params json.RawMessage) (any, error) {
		switch method {
		case "echo":
			return params, nil
		case "fail":
			return nil, errors.New("it broke")
		default:
			return nil, errUnknownMethod
		}
	})
	if err != nil {
		t.Fatal(err)
	}
	want := strings.Join([]string{
		`{"jsonrpc":"2.0","id":1,"result":["é<>"]}`,
		`{"jsonrpc":"2.0","id":"two","error":{"code":-32000,"message":"it broke"}}`,
		`{"jsonrpc":"2.0","id":3,"error":{"code":-32601,"message":"the plugin can't answer dependencies"}}`,
		`{"jsonrpc":"2.0","id":4,"error":{"code":-32601,"message":"the plugin can't answer that"}}`,
		`{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"the message is not an object"}}`,
		`{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"the line is not JSON"}}`,
	}, "\n") + "\n"
	if output.String() != want {
		t.Errorf("got\n%s\nwant\n%s", output.String(), want)
	}
}

func TestStopsAtTheEndOfInputWithoutANewline(t *testing.T) {
	var output strings.Builder
	err := serve(strings.NewReader(`{"jsonrpc":"2.0","id":1,"method":"shutdown"}`), &output, (&plugin{}).handle)
	if err != nil || output.String() != `{"jsonrpc":"2.0","id":1,"result":null}`+"\n" {
		t.Errorf("got %q, %v", output.String(), err)
	}
}
