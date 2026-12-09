package axle.gradle;

import axle.plugin.Files;
import axle.plugin.Plugin.Version;
import java.io.IOException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

final class Builds {

    static final String LOCKFILE = "gradle.lockfile";
    static final Set<String> SETTINGS = Set.of("settings.gradle", "settings.gradle.kts");

    private static final List<String> BUILD_FILES = List.of("build.gradle.kts", "build.gradle");
    private static final Pattern INCLUDE = Pattern.compile("\\binclude\\b");
    private static final Pattern ROOT_NAME = Pattern.compile(
        "rootProject\\.name\\s*=\\s*[\"']([^\"']+)[\"']"
    );
    private static final Pattern PROJECT_DIR = Pattern.compile(
        "project\\s*\\(\\s*[\"']([^\"']+)[\"']\\s*\\)\\s*\\.projectDir\\s*=\\s*(?:file|new\\s+File)\\s*\\(" +
            "\\s*(?:(?:settingsDir|rootDir)\\s*,\\s*)?[\"']([^\"']+)[\"']\\s*\\)"
    );
    private static final Pattern PROJECT = Pattern.compile(
        "\\bproject\\s*\\(\\s*(?:path\\s*[:=]\\s*)?[\"']([^\"']*)[\"']"
    );
    private static final Pattern ACCESSOR = Pattern.compile(
        "\\bprojects((?:\\.[A-Za-z_][A-Za-z0-9_]*)+)"
    );

    record GradleProject(
        String path,
        String name,
        String folder,
        String build,
        List<String> dependencies,
        List<Version> lockfile
    ) {}

    private Builds() {}

    static String withoutComments(String text) {
        StringBuilder out = new StringBuilder(text.length());
        char quote = 0;
        for (int at = 0; at < text.length(); at++) {
            char character = text.charAt(at);
            char next = at + 1 < text.length() ? text.charAt(at + 1) : 0;
            if (quote != 0) {
                out.append(character);
                if (character == '\\' && next != 0) {
                    out.append(next);
                    at++;
                } else if (character == quote) {
                    quote = 0;
                }
            } else if (character == '/' && next == '/') {
                while (at < text.length() && text.charAt(at) != '\n') {
                    at++;
                }
                out.append('\n');
            } else if (character == '/' && next == '*') {
                int end = text.indexOf("*/", at + 2);
                at = end < 0 ? text.length() : end + 1;
                out.append(' ');
            } else {
                if (character == '"' || character == '\'') {
                    quote = character;
                }
                out.append(character);
            }
        }
        return out.toString();
    }

    private static int skipped(String text, int at) {
        while (at < text.length() && Character.isWhitespace(text.charAt(at))) {
            at++;
        }
        return at;
    }

    static List<String> included(String settings) {
        List<String> found = new ArrayList<>();
        Matcher include = INCLUDE.matcher(settings);
        while (include.find()) {
            int at = skipped(settings, include.end());
            if (at < settings.length() && settings.charAt(at) == '(') {
                at = skipped(settings, at + 1);
            }
            while (
                at < settings.length() &&
                (settings.charAt(at) == '"' || settings.charAt(at) == '\'')
            ) {
                int end = settings.indexOf(settings.charAt(at), at + 1);
                if (end < 0) {
                    break;
                }
                found.add(path(settings.substring(at + 1, end)));
                at = skipped(settings, end + 1);
                if (at >= settings.length() || settings.charAt(at) != ',') {
                    break;
                }
                at = skipped(settings, at + 1);
            }
        }
        return found;
    }

    static String path(String given) {
        String path = given.startsWith(":") ? given : ":" + given;
        return path.length() > 1 && path.endsWith(":")
            ? path.substring(0, path.length() - 1)
            : path;
    }

    private static String camel(String segment) {
        StringBuilder out = new StringBuilder();
        boolean upper = false;
        for (char character : segment.toCharArray()) {
            if (character == '-' || character == '_') {
                upper = true;
            } else {
                out.append(upper ? Character.toUpperCase(character) : character);
                upper = false;
            }
        }
        return out.toString();
    }

    static String accessor(String path) {
        List<String> parts = new ArrayList<>();
        for (String segment : path.substring(1).split(":")) {
            parts.add(camel(segment));
        }
        return String.join(".", parts);
    }

    static List<String> dependencies(String script, String current, Map<String, String> accessors) {
        Set<String> found = new LinkedHashSet<>();
        Matcher project = PROJECT.matcher(script);
        while (project.find()) {
            String given = project.group(1);
            if (given.startsWith(":")) {
                found.add(path(given));
            } else if (!given.isEmpty()) {
                found.add(path((current.equals(":") ? "" : current) + ":" + given));
            }
        }
        Matcher accessor = ACCESSOR.matcher(script);
        while (accessor.find()) {
            String chain = accessor.group(1).substring(1);
            accessors
                .entrySet()
                .stream()
                .filter(
                    entry -> chain.equals(entry.getKey()) || chain.startsWith(entry.getKey() + ".")
                )
                .max(Comparator.comparingInt(entry -> entry.getKey().length()))
                .ifPresent(entry -> found.add(entry.getValue()));
        }
        found.remove(current);
        return new ArrayList<>(found);
    }

    static List<Version> locked(String text) {
        List<Version> found = new ArrayList<>();
        for (String line : text.split("\n")) {
            String entry = line.strip().split("=", 2)[0];
            int last = entry.lastIndexOf(':');
            if (!line.startsWith("#") && entry.indexOf(':') < last) {
                found.add(new Version(entry.substring(0, last), entry.substring(last + 1)));
            }
        }
        return found;
    }

    private static String script(Path root, String folder) throws IOException {
        for (String name : BUILD_FILES) {
            if (Files.exists(root, Files.join(folder, name))) {
                return withoutComments(Files.read(root, Files.join(folder, name)));
            }
        }
        return null;
    }

    private static List<GradleProject> build(Path root, String settingsFile) throws IOException {
        String build = Files.parent(settingsFile);
        String settings = withoutComments(Files.read(root, settingsFile));
        Matcher named = ROOT_NAME.matcher(settings);
        String rootName = named.find()
            ? named.group(1)
            : build.isEmpty()
              ? String.valueOf(root.toAbsolutePath().getFileName())
              : build.substring(build.lastIndexOf('/') + 1);
        Map<String, String> folders = new LinkedHashMap<>();
        Set<String> explicit = new LinkedHashSet<>(List.of(":"));
        folders.put(":", build);
        for (String path : included(settings)) {
            explicit.add(path);
            String parent = "";
            for (String segment : path.substring(1).split(":")) {
                parent = parent + ":" + segment;
                folders.putIfAbsent(
                    parent,
                    Files.join(build, parent.substring(1).replace(':', '/'))
                );
            }
        }
        Matcher directory = PROJECT_DIR.matcher(settings);
        while (directory.find()) {
            String path = path(directory.group(1));
            if (folders.containsKey(path)) {
                folders.put(path, Files.normalize(Files.join(build, directory.group(2))));
            }
        }
        Map<String, String> accessors = new HashMap<>();
        Map<String, String> scripts = new HashMap<>();
        for (Map.Entry<String, String> entry : folders.entrySet()) {
            String script = script(root, entry.getValue());
            if (script != null) {
                scripts.put(entry.getKey(), script);
            }
            if (!entry.getKey().equals(":")) {
                accessors.put(accessor(entry.getKey()), entry.getKey());
            }
        }
        List<GradleProject> projects = new ArrayList<>();
        for (Map.Entry<String, String> entry : folders.entrySet()) {
            String path = entry.getKey();
            String folder = entry.getValue();
            if (!explicit.contains(path) && !scripts.containsKey(path)) {
                continue;
            }
            String name = path.equals(":") ? rootName : path.substring(path.lastIndexOf(':') + 1);
            String script = scripts.get(path);
            String lockfile = Files.join(folder, LOCKFILE);
            projects.add(
                new GradleProject(
                    path,
                    name,
                    folder,
                    build,
                    script == null ? List.of() : dependencies(script, path, accessors),
                    Files.exists(root, lockfile) ? locked(Files.read(root, lockfile)) : List.of()
                )
            );
        }
        return projects;
    }

    static List<GradleProject> read(Path root) throws IOException {
        List<String> listed = new ArrayList<>(Files.listed(root, SETTINGS));
        listed.sort(
            Comparator.comparingLong((String file) ->
                file
                    .chars()
                    .filter(c -> c == '/')
                    .count()
            ).thenComparing(Comparator.naturalOrder())
        );
        List<String> builds = new ArrayList<>();
        List<GradleProject> found = new ArrayList<>();
        for (String settings : listed) {
            String folder = Files.parent(settings);
            if (builds.stream().noneMatch(build -> Files.inside(folder, build))) {
                builds.add(folder);
                found.addAll(build(root, settings));
            }
        }
        return found;
    }
}
