package axle.plugin;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public final class Json {

    public record Number(String text) {}

    private final String text;
    private int at;

    private Json(String text) {
        this.text = text;
    }

    public static Object parse(String text) {
        Json parser = new Json(text);
        Object value = parser.value();
        parser.space();
        if (parser.at < text.length()) {
            throw parser.error("more after the value");
        }
        return value;
    }

    public static Map<String, Object> object(Object... keysAndValues) {
        Map<String, Object> object = new LinkedHashMap<>();
        for (int position = 0; position < keysAndValues.length; position += 2) {
            object.put((String) keysAndValues[position], keysAndValues[position + 1]);
        }
        return object;
    }

    public static Object get(Object value, String key) {
        return value instanceof Map<?, ?> object ? object.get(key) : null;
    }

    public static String string(Object value) {
        return value instanceof String text ? text : null;
    }

    public static List<?> array(Object value) {
        return value instanceof List<?> items ? items : List.of();
    }

    public static String write(Object value) {
        StringBuilder out = new StringBuilder();
        write(value, out);
        return out.toString();
    }

    private static void write(Object value, StringBuilder out) {
        switch (value) {
            case null -> out.append("null");
            case Boolean flag -> out.append(flag);
            case Number number -> out.append(number.text());
            case Integer number -> out.append(number);
            case String text -> quoted(text, out);
            case Map<?, ?> object -> {
                out.append('{');
                String separator = "";
                for (Map.Entry<?, ?> entry : object.entrySet()) {
                    out.append(separator);
                    quoted((String) entry.getKey(), out);
                    out.append(':');
                    write(entry.getValue(), out);
                    separator = ",";
                }
                out.append('}');
            }
            case Iterable<?> items -> {
                out.append('[');
                String separator = "";
                for (Object item : items) {
                    out.append(separator);
                    write(item, out);
                    separator = ",";
                }
                out.append(']');
            }
            default -> throw new IllegalArgumentException("can't write " + value.getClass());
        }
    }

    private static void quoted(String text, StringBuilder out) {
        out.append('"');
        for (int position = 0; position < text.length(); position++) {
            char character = text.charAt(position);
            switch (character) {
                case '"' -> out.append("\\\"");
                case '\\' -> out.append("\\\\");
                case '\n' -> out.append("\\n");
                case '\r' -> out.append("\\r");
                case '\t' -> out.append("\\t");
                default -> {
                    if (character < 0x20) {
                        out.append(String.format("\\u%04x", (int) character));
                    } else {
                        out.append(character);
                    }
                }
            }
        }
        out.append('"');
    }

    private IllegalArgumentException error(String what) {
        return new IllegalArgumentException(what + " at character " + at);
    }

    private void space() {
        while (at < text.length() && " \t\n\r".indexOf(text.charAt(at)) >= 0) {
            at++;
        }
    }

    private boolean eat(String word) {
        if (text.startsWith(word, at)) {
            at += word.length();
            return true;
        }
        return false;
    }

    private Object value() {
        space();
        if (at >= text.length()) {
            throw error("expected a value");
        }
        char next = text.charAt(at);
        if (next == '{') {
            return object();
        }
        if (next == '[') {
            return array();
        }
        if (next == '"') {
            return string();
        }
        if (next == '-' || Character.isDigit(next)) {
            return number();
        }
        if (eat("null")) {
            return null;
        }
        if (eat("true")) {
            return true;
        }
        if (eat("false")) {
            return false;
        }
        throw error("expected a value");
    }

    private Number number() {
        int start = at;
        while (at < text.length() && "+-.eE0123456789".indexOf(text.charAt(at)) >= 0) {
            at++;
        }
        return new Number(text.substring(start, at));
    }

    private List<Object> array() {
        at++;
        List<Object> items = new ArrayList<>();
        space();
        if (eat("]")) {
            return items;
        }
        while (true) {
            items.add(value());
            space();
            if (eat("]")) {
                return items;
            }
            if (!eat(",")) {
                throw error("expected , or ]");
            }
        }
    }

    private Map<String, Object> object() {
        at++;
        Map<String, Object> fields = new LinkedHashMap<>();
        space();
        if (eat("}")) {
            return fields;
        }
        while (true) {
            space();
            if (at >= text.length() || text.charAt(at) != '"') {
                throw error("expected a key");
            }
            String key = string();
            space();
            if (!eat(":")) {
                throw error("expected :");
            }
            fields.put(key, value());
            space();
            if (eat("}")) {
                return fields;
            }
            if (!eat(",")) {
                throw error("expected , or }");
            }
        }
    }

    private String string() {
        at++;
        StringBuilder out = new StringBuilder();
        while (true) {
            if (at >= text.length()) {
                throw error("unterminated string");
            }
            char character = text.charAt(at++);
            if (character == '"') {
                return out.toString();
            }
            if (character != '\\') {
                out.append(character);
                continue;
            }
            if (at >= text.length()) {
                throw error("unterminated string");
            }
            char escaped = text.charAt(at++);
            switch (escaped) {
                case '"', '\\', '/' -> out.append(escaped);
                case 'b' -> out.append('\b');
                case 'f' -> out.append('\f');
                case 'n' -> out.append('\n');
                case 'r' -> out.append('\r');
                case 't' -> out.append('\t');
                case 'u' -> {
                    if (at + 4 > text.length()) {
                        throw error("expected four hex digits");
                    }
                    try {
                        out.append((char) Integer.parseInt(text.substring(at, at + 4), 16));
                    } catch (NumberFormatException wrong) {
                        throw error("expected four hex digits");
                    }
                    at += 4;
                }
                default -> throw error("unknown escape");
            }
        }
    }
}
