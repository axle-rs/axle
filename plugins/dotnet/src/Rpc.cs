using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Axle.Plugin.Dotnet;

public delegate bool Handler(string method, JsonNode? parameters, out JsonNode? result);

public static class Rpc
{
    const int ParseError = -32_700;
    const int InvalidRequest = -32_600;
    const int MethodNotFound = -32_601;
    const int Failed = -32_000;

    public static readonly JsonSerializerOptions Written = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
    };

    static JsonObject Error(JsonNode? id, int code, string message) =>
        new()
        {
            ["jsonrpc"] = "2.0",
            ["id"] = id,
            ["error"] = new JsonObject { ["code"] = code, ["message"] = message },
        };

    static JsonObject Answer(JsonObject message, Handler handle)
    {
        var id = message["id"]?.DeepClone();
        var method = message["method"] is JsonValue value && value.TryGetValue(out string? name) ? name : null;
        try
        {
            if (method is not null && handle(method, message["params"], out var result))
            {
                return new JsonObject { ["jsonrpc"] = "2.0", ["id"] = id, ["result"] = result };
            }
        }
        catch (Exception error)
        {
            return Error(id, Failed, error.Message);
        }
        return Error(id, MethodNotFound, $"the plugin can't answer {method ?? "that"}");
    }

    public static void Serve(TextReader input, TextWriter output, Handler handle)
    {
        while (input.ReadLine() is { } line)
        {
            if (string.IsNullOrWhiteSpace(line))
            {
                continue;
            }
            JsonNode? message;
            try
            {
                message = JsonNode.Parse(line);
            }
            catch (JsonException)
            {
                Send(output, Error(null, ParseError, "the line is not JSON"));
                continue;
            }
            if (message is not JsonObject request)
            {
                Send(output, Error(null, InvalidRequest, "the message is not an object"));
                continue;
            }
            if (request["method"] is JsonValue method && method.TryGetValue(out string? name) && name == "exit")
            {
                return;
            }
            if (request.ContainsKey("id"))
            {
                Send(output, Answer(request, handle));
            }
        }
    }

    static void Send(TextWriter output, JsonObject message)
    {
        output.Write(message.ToJsonString(Written));
        output.Write('\n');
        output.Flush();
    }

    public static void Run(Handler handle)
    {
        var encoding = new UTF8Encoding(false);
        using var input = new StreamReader(Console.OpenStandardInput(), encoding);
        using var output = new StreamWriter(Console.OpenStandardOutput(), encoding);
        Console.SetOut(Console.Error);
        Serve(input, output, handle);
    }
}
