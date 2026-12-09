package main

import (
	"fmt"
	"os"
)

func main() {
	current := &plugin{}
	if err := serve(os.Stdin, os.Stdout, current.handle); err != nil {
		fmt.Fprintf(os.Stderr, "the go plugin couldn't talk to Axle: %v\n", err)
		os.Exit(1)
	}
}
