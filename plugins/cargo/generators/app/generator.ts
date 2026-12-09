import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({ variables }: GeneratorInput<{ name: string }>) {
    const { name } = variables
    return {
        '.gitignore': 'target/\n',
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
