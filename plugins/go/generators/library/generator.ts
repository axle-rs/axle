import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({ variables }: GeneratorInput<{ name: string }>) {
    const { name } = variables
    return {
        'README.md': `# ${name}\n\nTest it with \`go test ./...\`.\n`,
        'go.mod': `module ${name}\n\ngo 1.27\n`,
        [`${name}.go`]: `package ${name}

func Greet(name string) string {
	return "Hello, " + name
}
`,
        [`${name}_test.go`]: `package ${name}

import "testing"

func TestGreet(t *testing.T) {
	if got := Greet("Ada"); got != "Hello, Ada" {
		t.Errorf("Greet(\\"Ada\\") = %q", got)
	}
}
`,
    }
}
