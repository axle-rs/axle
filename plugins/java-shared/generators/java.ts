export const folder = (group: string) => group.replaceAll('.', '/')

export const sources = (group: string, app: boolean) => {
    const path = folder(group)
    const type = app ? 'App' : 'Greeter'
    const method = app
        ? `    static String greeting(String name) {
        return "Hello from " + name;
    }

    public static void main(String[] args) {
        System.out.println(greeting(args.length > 0 ? args[0] : "Java"));
    }`
        : `    public static String greet(String name) {
        return "Hello, " + name;
    }`
    const check = app
        ? 'assertEquals("Hello from Ada", App.greeting("Ada"));'
        : 'assertEquals("Hello, Ada", Greeter.greet("Ada"));'
    return {
        [`src/main/java/${path}/${type}.java`]: `package ${group};

public ${app ? 'final ' : ''}class ${type} {
${method}
}
`,
        [`src/test/java/${path}/${type}Test.java`]: `package ${group};

import static org.junit.jupiter.api.Assertions.assertEquals;

import org.junit.jupiter.api.Test;

class ${type}Test {
    @Test
    void ${app ? 'saysHello' : 'greetsByName'}() {
        ${check}
    }
}
`,
    }
}
