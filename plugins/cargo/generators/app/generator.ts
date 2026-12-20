import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { lockfile } from '../lockfile.ts'

export default function generate({ variables, root }: GeneratorInput<{ name: string }>) {
    const { name } = variables
    return {
        ...lockfile(root, name),
        '.gitignore': 'target/\n',
        'README.md': `# ${name}\n\nRun it with \`cargo run\`, and test it with \`cargo test\`.\n`,
        'Cargo.toml': `[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n`,
        'src/main.rs': `fn greeting(name: &str) -> String {
    format!("Hello from {name}")
}

fn main() {
    println!("{}", greeting("${name}"));
}

#[cfg(test)]
mod tests {
    use super::greeting;

    #[test]
    fn says_hello() {
        assert_eq!(greeting("Ada"), "Hello from Ada");
    }
}
`,
    }
}
