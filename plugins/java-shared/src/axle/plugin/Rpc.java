package axle.plugin;

import java.io.BufferedReader;
import java.io.BufferedWriter;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.io.PrintStream;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.util.Map;

public final class Rpc {

    public static final Object UNKNOWN = new Object();

    private static final int PARSE_ERROR = -32_700;
    private static final int INVALID_REQUEST = -32_600;
    private static final int METHOD_NOT_FOUND = -32_601;
    private static final int FAILED = -32_000;

    public interface Handler {
        Object handle(String method, Object params) throws Exception;
    }

    private Rpc() {}

    private static Map<String, Object> error(Object id, int code, String message) {
        return Json.object(
            "jsonrpc",
            "2.0",
            "id",
            id,
            "error",
            Json.object("code", code, "message", message)
        );
    }

    private static Map<String, Object> answer(Map<?, ?> message, Handler handler) {
        Object id = message.get("id");
        String method = Json.string(message.get("method"));
        try {
            Object result =
                method == null ? UNKNOWN : handler.handle(method, message.get("params"));
            if (result == UNKNOWN) {
                String named = method == null ? "that" : method;
                return error(id, METHOD_NOT_FOUND, "the plugin can't answer " + named);
            }
            return Json.object("jsonrpc", "2.0", "id", id, "result", result);
        } catch (Exception failure) {
            String reason =
                failure.getMessage() == null ? failure.toString() : failure.getMessage();
            return error(id, FAILED, reason);
        }
    }

    public static void serve(
        BufferedReader input,
        Writer output,
        Handler handler
    ) throws IOException {
        String line;
        while ((line = input.readLine()) != null) {
            if (line.isBlank()) {
                continue;
            }
            Object message;
            try {
                message = Json.parse(line);
            } catch (IllegalArgumentException notJson) {
                send(output, error(null, PARSE_ERROR, "the line is not JSON"));
                continue;
            }
            if (!(message instanceof Map<?, ?> request)) {
                send(output, error(null, INVALID_REQUEST, "the message is not an object"));
                continue;
            }
            if ("exit".equals(request.get("method"))) {
                return;
            }
            if (request.containsKey("id")) {
                send(output, answer(request, handler));
            }
        }
    }

    private static void send(Writer output, Map<String, Object> message) throws IOException {
        output.write(Json.write(message));
        output.write('\n');
        output.flush();
    }

    public static void run(Handler handler) throws IOException {
        PrintStream standardOutput = System.out;
        System.setOut(System.err);
        serve(
            new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8)),
            new BufferedWriter(new OutputStreamWriter(standardOutput, StandardCharsets.UTF_8)),
            handler
        );
    }
}
