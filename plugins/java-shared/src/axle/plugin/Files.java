package axle.plugin;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.FileVisitResult;
import java.nio.file.Path;
import java.nio.file.SimpleFileVisitor;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Deque;
import java.util.List;
import java.util.Set;
import java.util.TreeSet;

public final class Files {

    public static final boolean WINDOWS = System.getProperty("os.name").startsWith("Windows");

    private static final Set<String> SKIPPED = Set.of(
        ".git",
        ".axle",
        "node_modules",
        "target",
        "build",
        ".gradle"
    );

    private Files() {}

    public static String join(String folder, String name) {
        return folder.isEmpty() ? name : folder + "/" + name;
    }

    public static String parent(String path) {
        int slash = path.lastIndexOf('/');
        return slash < 0 ? "" : path.substring(0, slash);
    }

    public static boolean inside(String path, String folder) {
        return folder.isEmpty() || path.equals(folder) || path.startsWith(folder + "/");
    }

    public static String normalize(String path) {
        Deque<String> parts = new ArrayDeque<>();
        for (String part : path.replace('\\', '/').split("/")) {
            if (part.equals("..") && !parts.isEmpty() && !parts.peekLast().equals("..")) {
                parts.removeLast();
            } else if (!part.isEmpty() && !part.equals(".")) {
                parts.addLast(part);
            }
        }
        return String.join("/", parts);
    }

    public static String path(String from, String folder, String name) {
        List<String> parts = new ArrayList<>();
        String common = from;
        while (!inside(folder, common)) {
            parts.add("..");
            common = parent(common);
        }
        String rest = common.isEmpty()
            ? folder
            : folder.substring(Math.min(folder.length(), common.length() + 1));
        if (!rest.isEmpty()) {
            parts.addAll(Arrays.asList(rest.split("/")));
        }
        parts.add(name);
        if (parts.size() == 1 && !WINDOWS) {
            parts.addFirst(".");
        }
        String path = String.join(WINDOWS ? "\\" : "/", parts);
        return path.contains(" ") ? "\"" + path + "\"" : path;
    }

    private static boolean wanted(String path, Set<String> names) {
        List<String> parts = new ArrayList<>(Arrays.asList(path.split("/")));
        String name = parts.removeLast();
        return names.contains(name) && parts.stream().noneMatch(SKIPPED::contains);
    }

    private static List<String> tracked(Path root, Set<String> names) {
        try {
            Process git = new ProcessBuilder(
                "git",
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "-z"
            )
                .directory(root.toFile())
                .redirectError(ProcessBuilder.Redirect.DISCARD)
                .start();
            git.getOutputStream().close();
            String listed = new String(git.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
            if (git.waitFor() != 0) {
                return null;
            }
            return new ArrayList<>(
                Arrays.stream(listed.split("\0"))
                    .filter(path -> !path.isEmpty() && wanted(path, names) && exists(root, path))
                    .collect(TreeSet::new, TreeSet::add, TreeSet::addAll)
            );
        } catch (IOException notInstalled) {
            return null;
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            return null;
        }
    }

    private static List<String> walked(Path root, Set<String> names) throws IOException {
        TreeSet<String> found = new TreeSet<>();
        java.nio.file.Files.walkFileTree(
            root,
            new SimpleFileVisitor<>() {
                @Override
                public FileVisitResult preVisitDirectory(
                    Path folder,
                    BasicFileAttributes attributes
                ) {
                    return folder.equals(root) || !SKIPPED.contains(folder.getFileName().toString())
                        ? FileVisitResult.CONTINUE
                        : FileVisitResult.SKIP_SUBTREE;
                }

                @Override
                public FileVisitResult visitFile(Path file, BasicFileAttributes attributes) {
                    if (
                        attributes.isRegularFile() && names.contains(file.getFileName().toString())
                    ) {
                        found.add(root.relativize(file).toString().replace('\\', '/'));
                    }
                    return FileVisitResult.CONTINUE;
                }
            }
        );
        return new ArrayList<>(found);
    }

    public static List<String> listed(Path root, Set<String> names) throws IOException {
        List<String> found = tracked(root, names);
        return found == null ? walked(root, names) : found;
    }

    public static String read(Path root, String path) throws IOException {
        return java.nio.file.Files.readString(root.resolve(path), StandardCharsets.UTF_8);
    }

    public static boolean exists(Path root, String path) {
        return java.nio.file.Files.isRegularFile(root.resolve(path));
    }
}
