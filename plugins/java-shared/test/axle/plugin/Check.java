package axle.plugin;

import java.io.IOException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.stream.Stream;

public final class Check {

    public interface Body {
        void run() throws Exception;
    }

    private final List<String> failed = new ArrayList<>();
    private final List<Path> created = new ArrayList<>();
    private int ran;

    public void test(String name, Body body) {
        ran++;
        try {
            body.run();
            System.out.println("ok      " + name);
        } catch (Throwable failure) {
            failed.add(name);
            System.out.println("FAILED  " + name + ": " + failure);
        }
    }

    public static void equal(Object expected, Object actual) {
        if (!Objects.equals(expected, actual)) {
            throw new AssertionError("expected\n  " + expected + "\nbut got\n  " + actual);
        }
    }

    public static void that(boolean holds, String what) {
        if (!holds) {
            throw new AssertionError(what);
        }
    }

    public static String fails(Body body) throws Exception {
        try {
            body.run();
        } catch (IllegalArgumentException expected) {
            return expected.getMessage();
        }
        throw new AssertionError("it didn't fail");
    }

    public Path repository(Map<String, String> files) throws IOException {
        Path folder = java.nio.file.Files.createTempDirectory("axle-plugin-java-");
        created.add(folder);
        write(folder, files);
        return folder;
    }

    public static void write(Path folder, Map<String, String> files) throws IOException {
        for (Map.Entry<String, String> file : files.entrySet()) {
            Path path = folder.resolve(file.getKey());
            java.nio.file.Files.createDirectories(path.getParent());
            java.nio.file.Files.writeString(path, file.getValue(), StandardCharsets.UTF_8);
        }
    }

    public static void git(Path folder, String... arguments)
        throws IOException, InterruptedException
    {
        List<String> command = new ArrayList<>(List.of("git"));
        command.addAll(List.of(arguments));
        Process git = new ProcessBuilder(command).directory(folder.toFile()).inheritIO().start();
        that(git.waitFor() == 0, "git " + String.join(" ", arguments) + " failed");
    }

    public static List<String> talk(String main, List<Object> messages)
        throws IOException, InterruptedException
    {
        String java = ProcessHandle.current().info().command().orElse("java");
        Process plugin = new ProcessBuilder(java, main)
            .redirectError(ProcessBuilder.Redirect.INHERIT)
            .start();
        try (OutputStream input = plugin.getOutputStream()) {
            for (Object message : messages) {
                input.write((Json.write(message) + "\n").getBytes(StandardCharsets.UTF_8));
            }
        }
        String output = new String(plugin.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
        that(plugin.waitFor() == 0, "the plugin exits cleanly");
        that(!output.contains("\r"), "the plugin writes only \\n line endings");
        return output.lines().toList();
    }

    public void finish() throws IOException {
        for (Path folder : created) {
            try (Stream<Path> paths = java.nio.file.Files.walk(folder)) {
                for (Path path : paths.sorted(Comparator.reverseOrder()).toList()) {
                    path.toFile().setWritable(true);
                    java.nio.file.Files.deleteIfExists(path);
                }
            }
        }
        System.out.println(ran - failed.size() + " passed, " + failed.size() + " failed");
        if (!failed.isEmpty()) {
            System.exit(1);
        }
    }
}
