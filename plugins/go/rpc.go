package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
)

const (
	parseError     = -32700
	invalidRequest = -32600
	methodNotFound = -32601
	failed         = -32000
)

type handler func(method string, params json.RawMessage) (any, error)

var errUnknownMethod = errors.New("unknown method")

type rpcError struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}

type failure struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id"`
	Error   rpcError        `json:"error"`
}

type success struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id"`
	Result  any             `json:"result"`
}

var null = json.RawMessage("null")

func answer(message map[string]json.RawMessage, handle handler) (any, bool) {
	var method string
	isString := json.Unmarshal(message["method"], &method) == nil
	if isString && method == "exit" {
		return nil, false
	}
	id, hasID := message["id"]
	if !hasID {
		return nil, true
	}
	if !isString {
		return failure{"2.0", id, rpcError{methodNotFound, "the plugin can't answer that"}}, true
	}
	params := message["params"]
	if params == nil {
		params = null
	}
	result, err := handle(method, params)
	switch {
	case errors.Is(err, errUnknownMethod):
		return failure{"2.0", id, rpcError{methodNotFound, fmt.Sprintf("the plugin can't answer %s", method)}}, true
	case err != nil:
		return failure{"2.0", id, rpcError{failed, err.Error()}}, true
	default:
		return success{"2.0", id, result}, true
	}
}

func serve(input io.Reader, output io.Writer, handle handler) error {
	reader := bufio.NewReader(input)
	encoder := json.NewEncoder(output)
	encoder.SetEscapeHTML(false)
	for {
		line, readErr := reader.ReadBytes('\n')
		if readErr != nil && !errors.Is(readErr, io.EOF) {
			return readErr
		}
		if trimmed := bytes.TrimSpace(line); len(trimmed) > 0 {
			var reply any
			var message map[string]json.RawMessage
			switch {
			case !json.Valid(trimmed):
				reply = failure{"2.0", null, rpcError{parseError, "the line is not JSON"}}
			case json.Unmarshal(trimmed, &message) != nil || message == nil:
				reply = failure{"2.0", null, rpcError{invalidRequest, "the message is not an object"}}
			default:
				var going bool
				reply, going = answer(message, handle)
				if !going {
					return nil
				}
			}
			if reply != nil {
				if err := encoder.Encode(reply); err != nil {
					return err
				}
			}
		}
		if readErr != nil {
			return nil
		}
	}
}
