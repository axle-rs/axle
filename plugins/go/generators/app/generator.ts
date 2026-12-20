import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ name: string; http: 'true' | 'false' }>) {
    const { name } = variables
    const http = variables.http === 'true'
    return {
        '.gitignore': `/${name}\n/${name}.exe\n`,
        'README.md': `# ${name}\n\nRun it with \`go run .\`, and test it with \`go test ./...\`.\n`,
        'go.mod': `module ${name}\n\ngo 1.27\n`,
        'main.go': http
            ? `package main

import (
	"fmt"
	"log"
	"net/http"
)

func greeting(name string) string {
	return fmt.Sprintf("Hello from %s", name)
}

func main() {
	http.HandleFunc("GET /", func(w http.ResponseWriter, r *http.Request) {
		fmt.Fprintln(w, greeting("${name}"))
	})
	log.Println("Listening on http://localhost:8080")
	log.Fatal(http.ListenAndServe(":8080", nil))
}
`
            : `package main

import "fmt"

func greeting(name string) string {
	return fmt.Sprintf("Hello from %s", name)
}

func main() {
	fmt.Println(greeting("${name}"))
}
`,
        'main_test.go': `package main

import "testing"

func TestGreeting(t *testing.T) {
	if got := greeting("Ada"); got != "Hello from Ada" {
		t.Errorf("greeting(\\"Ada\\") = %q", got)
	}
}
`,
    }
}
