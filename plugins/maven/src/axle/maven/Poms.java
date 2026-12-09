package axle.maven;

import axle.plugin.Files;
import java.io.IOException;
import java.io.StringReader;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import javax.xml.XMLConstants;
import javax.xml.parsers.DocumentBuilder;
import javax.xml.parsers.DocumentBuilderFactory;
import javax.xml.parsers.ParserConfigurationException;
import org.w3c.dom.Element;
import org.w3c.dom.Node;
import org.xml.sax.InputSource;
import org.xml.sax.SAXException;

final class Poms {

    static final String MANIFEST = "pom.xml";

    record Coordinates(String groupId, String artifactId) {
        String key() {
            return groupId + ":" + artifactId;
        }
    }

    record Pom(
        String file,
        String folder,
        String top,
        Coordinates coordinates,
        Coordinates parent,
        String parentFile,
        List<String> modules,
        List<Coordinates> dependencies
    ) {}

    private Poms() {}

    private static DocumentBuilder builder() throws ParserConfigurationException {
        DocumentBuilderFactory factory = DocumentBuilderFactory.newInstance();
        factory.setFeature("http://apache.org/xml/features/disallow-doctype-decl", true);
        factory.setFeature("http://xml.org/sax/features/external-general-entities", false);
        factory.setFeature("http://xml.org/sax/features/external-parameter-entities", false);
        factory.setFeature(XMLConstants.FEATURE_SECURE_PROCESSING, true);
        factory.setXIncludeAware(false);
        factory.setExpandEntityReferences(false);
        DocumentBuilder builder = factory.newDocumentBuilder();
        builder.setErrorHandler(null);
        return builder;
    }

    private static List<Element> children(Element parent, String name) {
        List<Element> found = new ArrayList<>();
        if (parent == null) {
            return found;
        }
        for (Node node = parent.getFirstChild(); node != null; node = node.getNextSibling()) {
            if (node instanceof Element element && element.getTagName().equals(name)) {
                found.add(element);
            }
        }
        return found;
    }

    private static Element child(Element parent, String name) {
        List<Element> found = children(parent, name);
        return found.isEmpty() ? null : found.getFirst();
    }

    private static String text(Element parent, String name) {
        Element found = child(parent, name);
        return found == null ? null : found.getTextContent().strip();
    }

    private static String resolved(String value, String groupId, String parentGroupId) {
        if (value == null) {
            return null;
        }
        return value
            .replace("${project.groupId}", groupId)
            .replace("${pom.groupId}", groupId)
            .replace("${project.parent.groupId}", parentGroupId == null ? "" : parentGroupId);
    }

    private static String pomAt(String path) {
        return path.endsWith(".xml") ? path : Files.join(path, MANIFEST);
    }

    static Pom parse(Path root, String file, String top) throws IOException {
        Element project;
        try {
            project = builder()
                .parse(new InputSource(new StringReader(Files.read(root, file))))
                .getDocumentElement();
        } catch (SAXException | ParserConfigurationException mistake) {
            throw new IllegalArgumentException(file + " has a mistake: " + mistake.getMessage());
        }
        String folder = Files.parent(file);
        Element parentElement = child(project, "parent");
        Coordinates parent =
            parentElement == null
                ? null
                : new Coordinates(
                      text(parentElement, "groupId"),
                      text(parentElement, "artifactId")
                  );
        String relativePath = parentElement == null ? null : text(parentElement, "relativePath");
        String parentFile =
            parentElement == null || "".equals(relativePath)
                ? null
                : pomAt(
                      Files.normalize(
                          Files.join(folder, relativePath == null ? "../pom.xml" : relativePath)
                      )
                  );
        String parentGroupId = parent == null ? null : parent.groupId();
        String ownGroupId = text(project, "groupId");
        String groupId = ownGroupId == null ? parentGroupId : ownGroupId;
        Coordinates coordinates = new Coordinates(groupId, text(project, "artifactId"));
        if (coordinates.artifactId() == null) {
            throw new IllegalArgumentException(file + " has no artifactId");
        }
        List<String> modules = new ArrayList<>();
        for (String list : List.of("modules", "subprojects")) {
            for (Element module : children(
                child(project, list),
                list.substring(0, list.length() - 1)
            )) {
                modules.add(
                    pomAt(Files.normalize(Files.join(folder, module.getTextContent().strip())))
                );
            }
        }
        List<Coordinates> dependencies = children(child(project, "dependencies"), "dependency")
            .stream()
            .map(dependency ->
                new Coordinates(
                    resolved(text(dependency, "groupId"), groupId, parentGroupId),
                    text(dependency, "artifactId")
                )
            )
            .toList();
        return new Pom(file, folder, top, coordinates, parent, parentFile, modules, dependencies);
    }

    private static void visit(
        Path root,
        String file,
        String top,
        Map<String, Pom> reached
    ) throws IOException {
        if (reached.containsKey(file) || !Files.exists(root, file)) {
            return;
        }
        Pom pom = parse(root, file, top);
        reached.put(file, pom);
        for (String module : pom.modules()) {
            visit(root, module, top, reached);
        }
    }

    static List<Pom> read(Path root) throws IOException {
        List<String> listed = new ArrayList<>(Files.listed(root, Set.of(MANIFEST)));
        listed.sort(
            Comparator.comparingLong((String file) ->
                file
                    .chars()
                    .filter(c -> c == '/')
                    .count()
            ).thenComparing(Comparator.naturalOrder())
        );
        Map<String, Pom> reached = new LinkedHashMap<>();
        for (String file : listed) {
            boolean resource = reached
                .values()
                .stream()
                .anyMatch(pom -> Files.inside(file, Files.join(pom.folder(), "src")));
            if (!reached.containsKey(file) && !resource) {
                visit(root, file, Files.parent(file), reached);
            }
        }
        for (Pom pom : List.copyOf(reached.values())) {
            if (pom.parentFile() != null && !reached.containsKey(pom.parentFile())) {
                visit(root, pom.parentFile(), Files.parent(pom.parentFile()), reached);
            }
        }
        return List.copyOf(reached.values());
    }
}
