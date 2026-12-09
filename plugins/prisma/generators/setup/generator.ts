import type { GeneratorInput } from '@axle-rs/plugin/generators'
const URLS = {
    postgresql: 'postgresql://postgres:postgres@localhost:5432/app',
    mysql: 'mysql://root:root@localhost:3306/app',
    sqlite: 'file:./dev.db',
}

export default function generate({
    variables,
}: GeneratorInput<{ package: string; database: 'postgresql' | 'mysql' | 'sqlite' }>) {
    const database = variables.database
    return {
        'prisma/schema.prisma': `generator client {
    provider = "prisma-client"
    output   = "../src/generated/prisma"
}

datasource db {
    provider = "${database}"
}

model User {
    id    Int     @id @default(autoincrement())
    email String  @unique
    name  String?
}
`,
        'prisma.config.ts': `import 'dotenv/config'
import { defineConfig } from 'prisma/config'

export default defineConfig({
    schema: 'prisma/schema.prisma',
    migrations: { path: 'prisma/migrations' },
    datasource: { url: process.env.DATABASE_URL },
})
`,
        '.env.example': `DATABASE_URL="${URLS[database]}"\n`,
        '.gitignore': 'src/generated/prisma/\n.env\n',
        'package.json': {
            json: {
                scripts: {
                    'db:generate': 'prisma generate',
                    'db:migrate': 'prisma migrate dev',
                    'db:studio': 'prisma studio',
                },
                dependencies: { '@prisma/client': '^7.10.1' },
                devDependencies: { dotenv: '^18.0.10', prisma: '^7.10.1' },
            },
        },
    }
}
