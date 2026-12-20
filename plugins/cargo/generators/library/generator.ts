import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { lockfile } from '../lockfile.ts'

export default function generate({ variables, root }: GeneratorInput<{ name: string }>) {
    const { name } = variables
    return {
        ...lockfile(root, name),
        '.gitignore': 'target/\n',
        'README.md': `# ${name}\n\nTest it with \`cargo test\`.\n`,
        'Cargo.toml': `[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n`,
        'src/lib.rs': `pub fn greet(name: &str) -> String {
    format!("Hello, {name}")
}
`,
        'tests/greet.rs': `use ${name.replaceAll('-', '_')}::greet;

#[test]
fn greets_by_name() {
    assert_eq!(greet("Ada"), "Hello, Ada");
}
`,
    }
}
